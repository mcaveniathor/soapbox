//! The player's own account, and their search for a ranked match.

use std::time::Duration;

use bevy::prelude::*;

use super::Service;
use super::api::{AskRanked, Search, SignIn, SignedIn, SignedProfile};
use super::http::{Answer, Failed};
use super::profile::Profile;
use crate::GameInfo;
use crate::multiplayer::{LeftMatch, Refusal, Session};

/// The player's account with the service. With Steam, the game signs in by
/// itself; without, there is none.
#[derive(Resource, Default)]
pub struct Account {
    key: String,
    profile: Option<Profile>,
    signed: Option<SignedProfile>,
    proof: Option<SignIn>,
    signing_in: Option<Answer<SignedIn>>,
    refreshing: Option<Answer<SignedProfile>>,
    deleting: Option<Answer<()>>,
    /// Why it isn't there, in words for the player.
    problem: Option<String>,
    again: Option<Duration>,
}

/// How long to wait before trying to sign in again.
const AGAIN: Duration = Duration::from_secs(30);

impl Account {
    /// Rank, unlocks and numbers, once signed in.
    pub fn profile(&self) -> Option<&Profile> {
        self.profile.as_ref()
    }

    /// Why the player isn't signed in, if something went wrong.
    pub fn problem(&self) -> Option<&str> {
        self.problem.as_deref()
    }

    /// Whether this copy of the game can sign in at all.
    pub fn possible(&self) -> bool {
        self.proof.is_some() || self.profile.is_some() || self.signing_in.is_some()
    }

    pub(crate) fn signed(&self) -> Option<&SignedProfile> {
        self.signed.as_ref()
    }

    fn take(&mut self, signed: SignedProfile) {
        // It came straight from the service, so there is no need to check it.
        self.profile = serde_json::from_str(&signed.text).ok();
        self.signed = Some(signed);
        self.problem = None;
    }

    fn sign_out(&mut self) {
        (self.key, self.profile, self.signed) = default();
    }
}

/// A search for a ranked match.
#[derive(Resource)]
pub struct RankedSearch {
    since: Duration,
    next: Duration,
    answer: Option<Answer<Search>>,
    no_server: bool,
}

impl RankedSearch {
    /// How long it has been going on.
    pub fn waited(&self, now: Duration) -> Duration {
        now.saturating_sub(self.since)
    }

    /// Whether there are enough players, but no server is free.
    pub fn needs_server(&self) -> bool {
        self.no_server
    }
}

/// How often to ask how it's going. It also tells the service that we're still there.
const ASK_EVERY: Duration = Duration::from_secs(2);

/// What a player can do with their account.
pub trait AccountCommands {
    /// Look for a ranked match, and join it. [`RankedSearch`] says how it's
    /// going, and [`LeftMatch`] why it ended without one.
    fn find_ranked(&mut self);
    /// Stop looking.
    fn stop_finding_ranked(&mut self);
    /// Get the newest rank from the service. It also happens after every match.
    fn refresh_profile(&mut self);
    /// Delete the account and everything the service knows about it.
    fn delete_account(&mut self);
    /// Sign in with nothing but a name. Only a service with `test_accounts`
    /// takes it.
    fn sign_in_for_testing(&mut self, name: &str);
}

impl AccountCommands for Commands<'_, '_> {
    fn find_ranked(&mut self) {
        self.queue(|world: &mut World| {
            let now = world.resource::<Time<Real>>().elapsed();
            world.insert_resource(RankedSearch { since: now, next: now, answer: None, no_server: false });
        });
    }

    fn stop_finding_ranked(&mut self) {
        self.queue(|world: &mut World| {
            if world.remove_resource::<RankedSearch>().is_some() {
                let key = &world.resource::<Account>().key;
                // If this doesn't arrive, the service notices the silence.
                let _: Answer<()> = world.resource::<Service>().ask("ranked/stop", key).post(&());
            }
        });
    }

    fn refresh_profile(&mut self) {
        self.queue(refresh);
    }

    fn delete_account(&mut self) {
        self.queue(|world: &mut World| {
            let answer = world.resource::<Service>().ask("profile/delete", &world.resource::<Account>().key).post(&());
            world.resource_mut::<Account>().deleting = Some(answer);
        });
    }

    fn sign_in_for_testing(&mut self, name: &str) {
        let proof = SignIn::Test(name.into());
        self.queue(move |world: &mut World| world.resource_mut::<Account>().proof = Some(proof));
    }
}

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<Account>().add_systems(
        Update,
        (sign_in, refresh.run_if(back_from_a_match), read_answers, search.run_if(resource_exists::<RankedSearch>))
            .chain(),
    );
    #[cfg(feature = "steam")]
    app.add_systems(Update, steam::ask_ticket.before(sign_in));
}

fn back_from_a_match(session: Res<Session>, mut last: Local<Session>) -> bool {
    let before = std::mem::replace(&mut *last, *session);
    before == Session::Joined && *session == Session::None
}

fn refresh(world: &mut World) {
    let account = world.resource::<Account>();
    if !account.key.is_empty() {
        let answer = world.resource::<Service>().ask("profile", &account.key).get();
        world.resource_mut::<Account>().refreshing = Some(answer);
    }
}

fn sign_in(mut account: ResMut<Account>, service: Res<Service>, time: Res<Time<Real>>) {
    let waiting = account.again.is_some_and(|at| time.elapsed() < at);
    if !account.key.is_empty() || account.signing_in.is_some() || waiting {
        return;
    }
    // A ticket is only good once.
    if let Some(proof) = account.bypass_change_detection().proof.take() {
        account.signing_in = Some(service.ask("sign-in", "").post(&proof));
        if let SignIn::Test(_) = proof {
            account.proof = Some(proof);
        }
    }
}

fn read_answers(mut account: ResMut<Account>, time: Res<Time<Real>>) {
    if let Some(answer) = account.signing_in.as_ref().and_then(Answer::take) {
        account.signing_in = None;
        account.again = Some(time.elapsed() + AGAIN);
        match answer {
            Ok(signed_in) => {
                account.key = signed_in.key;
                account.take(signed_in.profile);
                info!("Signed in to the game's service");
            }
            Err(why) => {
                warn!("Couldn't sign in to the game's service: {why:?}");
                account.problem = Some(why.to_string());
            }
        }
    }
    if let Some(answer) = account.refreshing.as_ref().and_then(Answer::take) {
        account.refreshing = None;
        match answer {
            Ok(signed) => account.take(signed),
            // The session ended. Start another.
            Err(Failed::Refused(_)) => account.sign_out(),
            Err(why) => warn!("Couldn't get the newest rank: {why:?}"),
        }
    }
    if let Some(answer) = account.deleting.as_ref().and_then(Answer::take) {
        account.deleting = None;
        match answer {
            Ok(()) => {
                account.sign_out();
                // Signing in would make a new one at once.
                account.again = Some(Duration::MAX);
                account.problem = Some("Your online data is deleted. Restart the game to start again.".into());
            }
            Err(why) => account.problem = Some(why.to_string()),
        }
    }
}

fn search(
    mut search: ResMut<RankedSearch>,
    account: Res<Account>,
    service: Res<Service>,
    game: Res<GameInfo>,
    time: Res<Time<Real>>,
    mut left: MessageWriter<LeftMatch>,
    mut commands: Commands,
) {
    let mut stop = |why: String| {
        commands.remove_resource::<RankedSearch>();
        left.write(LeftMatch(Refusal::Other(why)));
    };
    if account.key.is_empty() {
        return stop(account.problem.clone().unwrap_or("Sign in first.".into()));
    }
    let now = time.elapsed();
    match search.bypass_change_detection().answer.as_ref().and_then(Answer::take) {
        Some(answer) => {
            search.answer = None;
            match answer {
                Ok(Search::Found(pass)) => {
                    commands.remove_resource::<RankedSearch>();
                    commands.queue(move |world: &mut World| crate::multiplayer::join_ranked(world, pass));
                    return;
                }
                Ok(state) => search.no_server = state == Search::NoServer,
                Err(Failed::Refused(why)) => return stop(why),
                // One lost question doesn't end the search.
                Err(why) if search.waited(now) > AGAIN => return stop(why.to_string()),
                Err(why) => warn!("{why:?}"),
            }
        }
        None if search.answer.is_some() => return,
        None => {}
    }
    if now >= search.next {
        search.next = now + ASK_EVERY;
        search.answer =
            Some(service.ask("ranked/search", &account.key).post(&AskRanked { version: game.online_version.clone() }));
    }
}

#[cfg(feature = "steam")]
mod steam {
    use std::sync::{Arc, Mutex};

    use steamworks::{CallbackHandle, TicketForWebApiResponse};

    use super::*;
    use crate::service::api::{STEAM_IDENTITY, to_hex};
    use crate::steam::Steam;

    #[derive(Default)]
    pub(super) struct Tickets {
        /// Steam stops telling us when this is dropped.
        callback: Option<CallbackHandle>,
        arrived: Arc<Mutex<Option<String>>>,
        asked: Option<Duration>,
    }

    /// Prove to the service who we are, with a ticket that only Steam can write.
    pub(super) fn ask_ticket(
        steam: Option<Res<Steam>>,
        mut account: ResMut<Account>,
        time: Res<Time<Real>>,
        mut tickets: Local<Tickets>,
    ) {
        let Some(client) = steam.as_ref().and_then(|s| s.client()) else { return };
        if let Some(ticket) = tickets.arrived.lock().ok().and_then(|mut t| t.take()) {
            account.proof = Some(SignIn::Steam(ticket));
            return;
        }
        let now = time.elapsed();
        let waiting = |at: Option<Duration>| at.is_some_and(|at| now < at);
        let busy = !account.key.is_empty() || account.proof.is_some() || account.signing_in.is_some();
        if busy || waiting(account.again) || waiting(tickets.asked.map(|at| at + AGAIN)) {
            return;
        }
        if tickets.callback.is_none() {
            let arrived = tickets.arrived.clone();
            tickets.callback = Some(client.register_callback(move |answer: TicketForWebApiResponse| {
                let length = (answer.ticket_len.max(0) as usize).min(answer.ticket.len());
                match answer.result {
                    Ok(()) => {
                        *arrived.lock().unwrap_or_else(|e| e.into_inner()) = Some(to_hex(&answer.ticket[..length]))
                    }
                    Err(e) => warn!("Steam won't say who we are: {e}"),
                }
            }));
        }
        tickets.asked = Some(now);
        client.user().authentication_session_ticket_for_webapi(STEAM_IDENTITY);
    }
}
