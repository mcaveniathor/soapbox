//! Lobbies and invitations. A lobby is how players find each other; the match
//! itself runs over a connection to the lobby's owner, whose address Steam
//! keeps to itself.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use bevy::prelude::*;
use steamworks::{
    CallbackHandle, GameLobbyJoinRequested, GameRichPresenceJoinRequested, LobbyId, LobbyKey, LobbyType, Matchmaking,
    ServerListCallbacks, ServerListRequest, StringFilter, StringFilterKind,
};

use super::listing::{Listing, Listings, OwnListing, RunBy};
use super::session::{self, HostOn, Join, JoinTo, Match, MultiplayerSettings, Session, SessionCommands};
use super::{Player, Refusal};
use crate::GameInfo;
use crate::steam::{Steam, tags};

/// Many games in development share an App ID, so lobbies say whose they are.
const GAME: &str = "game";
const VERSION: &str = "version";
const NAME: &str = "name";
const PASSWORD: &str = "password";
const STARTED: &str = "started";

/// What Steam answers, some time later and on whichever thread runs its callbacks.
enum Answer {
    /// The kind of lobby goes along, so friends can be invited straight away.
    Created(u32, Result<LobbyId, String>, HostOn),
    Entered(u32, Result<LobbyId, ()>),
    Found(u32, Vec<LobbyId>),
    Invited(JoinTo),
}

/// Our side of Steam's lobbies.
#[derive(Resource)]
struct Lobbies {
    answers: Arc<Mutex<Vec<Answer>>>,
    ours: Option<LobbyId>,
    /// Counts up when a lobby is no longer wanted, so late answers can be told apart.
    turn: u32,
    search: u32,
    /// Steam stops telling us when these are dropped.
    _invitations: Vec<CallbackHandle>,
}

impl Lobbies {
    fn answer(&self) -> impl Fn(Answer) + Send + Sync + 'static {
        let answers = self.answers.clone();
        move |answer| answers.lock().unwrap_or_else(|e| e.into_inner()).push(answer)
    }
}

pub(super) fn plugin(app: &mut App) {
    app.init_non_send::<Servers>()
        .add_systems(Startup, start)
        .add_systems(Update, read_servers)
        .add_systems(Update, (read_answers, describe).chain().run_if(resource_exists::<Lobbies>));
}

fn start(world: &mut World) {
    let Some(client) = client(world) else { return };
    client.networking_utils().init_relay_network_access();
    let mut lobbies = Lobbies { answers: default(), ours: None, turn: 0, search: 0, _invitations: Vec::new() };
    let (lobby, friend) = (lobbies.answer(), lobbies.answer());
    lobbies._invitations = vec![
        client.register_callback(move |e: GameLobbyJoinRequested| {
            lobby(Answer::Invited(JoinTo::Lobby(e.lobby_steam_id.raw())));
        }),
        client.register_callback(move |e: GameRichPresenceJoinRequested| {
            if let Some(to) = invitation(e.connect.split_whitespace()) {
                friend(Answer::Invited(to));
            }
        }),
    ];
    // An invitation accepted while the game was closed.
    let args: Vec<String> = std::env::args().collect();
    if let Some(to) = invitation(args.iter().map(String::as_str)) {
        lobbies.answer()(Answer::Invited(to));
    }
    world.insert_resource(lobbies);
}

/// Where the words after the program's name say to go. Steam adds the first
/// two for invitations; the last also works by hand.
pub(super) fn invitation<'a>(words: impl Iterator<Item = &'a str>) -> Option<JoinTo> {
    let words: Vec<&str> = words.collect();
    words.windows(2).find_map(|pair| match pair {
        ["+connect_lobby", id] => id.parse().ok().map(JoinTo::Lobby),
        ["+connect_steam", id] => id.parse().ok().map(JoinTo::Steam),
        ["+connect", address] => address.parse().ok().map(JoinTo::Address),
        _ => None,
    })
}

fn client(world: &World) -> Option<steamworks::Client> {
    world.get_resource::<Steam>()?.client().cloned()
}

pub(super) fn needs_steam(world: &World) -> Result<(), Refusal> {
    if client(world).is_some() { Ok(()) } else { Err(Refusal::Other("Start Steam to play online.".into())) }
}

/// Open a lobby for a match that was just started.
pub(super) fn create_lobby(world: &mut World, on: HostOn) {
    let kind = match on {
        HostOn::SteamFriends => LobbyType::FriendsOnly,
        HostOn::SteamPublic => LobbyType::Public,
        #[allow(unreachable_patterns)]
        _ => return,
    };
    let (Some(client), Some(lobbies)) = (client(world), world.get_resource::<Lobbies>()) else { return };
    let (answer, turn) = (lobbies.answer(), lobbies.turn);
    let players = world.resource::<MultiplayerSettings>().max_players;
    // Steam's own limit is 250.
    client.matchmaking().create_lobby(kind, players.min(250) as u32, move |made| {
        answer(Answer::Created(turn, made.map_err(|e| e.to_string()), on));
    });
}

/// Enter a lobby. The connection to its owner follows.
pub(super) fn enter_lobby(world: &mut World, id: u64) -> Result<(), Refusal> {
    needs_steam(world)?;
    let (Some(client), Some(lobbies)) = (client(world), world.get_resource::<Lobbies>()) else { return Ok(()) };
    let (answer, turn) = (lobbies.answer(), lobbies.turn);
    client.matchmaking().join_lobby(LobbyId::from_raw(id), move |entered| answer(Answer::Entered(turn, entered)));
    Ok(())
}

/// Leave the lobby and forget about any that was still being opened.
pub(super) fn leave_lobby(world: &mut World) {
    let Some(client) = client(world) else { return };
    world.remove_resource::<OwnListing>();
    let Some(mut lobbies) = world.get_resource_mut::<Lobbies>() else { return };
    lobbies.turn += 1;
    if let Some(lobby) = lobbies.ours.take() {
        client.matchmaking().leave_lobby(lobby);
    }
    client.friends().set_rich_presence("connect", None);
}

/// Tell Steam how friends can follow us to a server, which has no lobby.
pub(super) fn say_where(world: &World, to: JoinTo) {
    let Some(client) = client(world) else { return };
    let connect = match to {
        JoinTo::Lobby(_) => return,
        // Its number changes when it restarts.
        #[cfg(feature = "service")]
        JoinTo::Listed(_) => return,
        JoinTo::Steam(id) => format!("+connect_steam {id}"),
        JoinTo::Address(address) => format!("+connect {address}"),
    };
    client.friends().set_rich_presence("connect", Some(&connect));
}

/// Look for public lobbies of this game.
pub(super) fn find(world: &mut World) {
    let Some(client) = client(world) else { return };
    let game = world.resource::<GameInfo>().id.clone();
    let Some(mut lobbies) = world.get_resource_mut::<Lobbies>() else { return };
    lobbies.search += 1;
    let (answer, search) = (lobbies.answer(), lobbies.search);
    world.resource_mut::<Listings>().waiting += 1;
    let matchmaking = client.matchmaking();
    matchmaking.add_request_lobby_list_string_filter(StringFilter(LobbyKey::new(GAME), &game, StringFilterKind::Equal));
    matchmaking.request_lobby_list(move |found| answer(Answer::Found(search, found.unwrap_or_default())));
    find_servers(world, &client);
}

/// The dedicated servers Steam is asking for us. It can only be used from the
/// thread that asked.
#[derive(Default)]
struct Servers(Option<Arc<Mutex<ServerListRequest>>>);

fn find_servers(world: &mut World, client: &steamworks::Client) {
    // One that is still going can't be stopped, and will be as good as new.
    if world.non_send::<Servers>().0.is_none() {
        let tag = tags::id(world.resource::<GameInfo>());
        let filters = HashMap::from([("gametagsand", tag.as_str())]);
        let nothing = ServerListCallbacks::new(Box::new(|_, _| {}), Box::new(|_, _| {}), Box::new(|_, _| {}));
        let app_id = client.utils().app_id();
        match client.matchmaking_servers().internet_server_list(app_id, &filters, nothing) {
            Ok(request) => world.non_send_mut::<Servers>().0 = Some(request),
            Err(()) => return warn!("Steam can't look for servers of {tag:?}"),
        }
        world.resource_mut::<Listings>().waiting += 1;
    }
}

fn read_servers(mut servers: NonSendMut<Servers>, mut listings: ResMut<Listings>, game: Res<GameInfo>) {
    let Some(shared) = &servers.0 else { return };
    let Ok(mut request) = shared.lock() else { return };
    if request.is_refreshing() != Ok(false) {
        return;
    }
    let count = request.get_server_count().unwrap_or_default();
    let found: Vec<Listing> = (0..count)
        .filter_map(|i| {
            let server = request.get_server_details(i).ok()?;
            let (version, players) = tags::read(&server.tags, &game)?;
            server.successful_response.then(|| Listing {
                name: super::players::clean_name(&server.server_name),
                players,
                max_players: server.max_players.max(0) as usize,
                password: server.have_password,
                version,
                ping: Some(server.ping),
                run_by: RunBy::Community,
                to: JoinTo::Steam(server.steamid),
            })
        })
        .collect();
    let _ = request.release();
    drop(request);
    servers.0 = None;
    listings.found(found);
}

fn read_answers(world: &mut World) {
    let answers = world.resource::<Lobbies>().answers.clone();
    let answers = std::mem::take(&mut *answers.lock().unwrap_or_else(|e| e.into_inner()));
    let Some(client) = client(world) else { return };
    let matchmaking = client.matchmaking();
    for answer in answers {
        let turn = world.resource::<Lobbies>().turn;
        match answer {
            Answer::Created(theirs, Ok(lobby), _) | Answer::Entered(theirs, Ok(lobby)) if theirs != turn => {
                matchmaking.leave_lobby(lobby);
            }
            Answer::Created(theirs, Err(_), _) | Answer::Entered(theirs, Err(())) if theirs != turn => {}
            Answer::Created(_, Ok(lobby), on) => {
                let game = world.resource::<GameInfo>();
                matchmaking.set_lobby_data(lobby, GAME, &game.id);
                matchmaking.set_lobby_data(lobby, VERSION, &game.online_version);
                world.insert_resource(OwnListing(JoinTo::Lobby(lobby.raw())));
                world.resource_mut::<Lobbies>().ours = Some(lobby);
                // Nobody else can find it.
                if on == HostOn::SteamFriends {
                    client.friends().activate_invite_dialog(lobby);
                }
            }
            Answer::Created(_, Err(why), _) => {
                session::leave(world, Some(Refusal::Other(format!("Steam couldn't open a lobby: {why}."))));
            }
            Answer::Entered(_, Ok(lobby)) => {
                world.resource_mut::<Lobbies>().ours = Some(lobby);
                let owner = matchmaking.lobby_owner(lobby).raw();
                session::connect(world, JoinTo::Steam(owner));
            }
            Answer::Entered(_, Err(())) => {
                session::leave(world, Some(Refusal::Other("That match is full or has ended.".into())));
            }
            Answer::Found(search, lobbies) if search == world.resource::<Lobbies>().search => {
                let found: Vec<Listing> = lobbies.into_iter().map(|l| listing(&matchmaking, l)).collect();
                world.resource_mut::<Listings>().found(found);
            }
            Answer::Found(..) => {}
            Answer::Invited(to) => {
                world.commands().join_match(Join { to, password: String::new() });
                world.flush();
            }
        }
    }
}

fn listing(matchmaking: &Matchmaking, lobby: LobbyId) -> Listing {
    let data = |key| matchmaking.lobby_data(lobby, key).unwrap_or_default();
    Listing {
        name: super::players::clean_name(&data(NAME)),
        players: matchmaking.lobby_member_count(lobby),
        max_players: matchmaking.lobby_member_limit(lobby).unwrap_or_default(),
        password: !data(PASSWORD).is_empty(),
        version: data(VERSION),
        ping: None,
        run_by: RunBy::Player,
        to: JoinTo::Lobby(lobby.raw()),
    }
}

/// Keep what our lobby says about the match up to date.
fn describe(
    lobbies: Res<Lobbies>,
    steam: Res<Steam>,
    session: Res<Session>,
    settings: Res<MultiplayerSettings>,
    matches: Query<Ref<Match>>,
    players: Query<(), With<Player>>,
    mut last: Local<Option<(LobbyId, bool)>>,
) {
    let (Some(client), Some(lobby), Session::Hosting, Ok(m)) =
        (steam.client(), lobbies.ours, *session, matches.single())
    else {
        *last = None;
        return;
    };
    let joinable = players.iter().len() < m.max_players && (!m.playing || settings.join_mid_match);
    let new = last.is_none_or(|(id, _)| id != lobby);
    let matchmaking = client.matchmaking();
    if new || last.is_some_and(|(_, was)| was != joinable) {
        *last = Some((lobby, joinable));
        matchmaking.set_lobby_joinable(lobby, joinable);
    }
    if new || m.is_changed() || settings.is_changed() {
        matchmaking.set_lobby_data(lobby, NAME, &m.name);
        matchmaking.set_lobby_data(lobby, PASSWORD, if settings.password.is_empty() { "" } else { "yes" });
        matchmaking.set_lobby_data(lobby, STARTED, if m.playing { "yes" } else { "" });
    }
}

/// Steam's own way to invite people.
pub trait InviteCommands {
    /// Open the overlay's list of friends to invite. Does nothing outside a
    /// match in a Steam lobby, or without the overlay.
    fn invite_friends(&mut self);
}

impl InviteCommands for Commands<'_, '_> {
    fn invite_friends(&mut self) {
        self.queue(|world: &mut World| {
            let (Some(client), Some(lobbies)) = (client(world), world.get_resource::<Lobbies>()) else { return };
            if let Some(lobby) = lobbies.ours {
                client.friends().activate_invite_dialog(lobby);
            }
        });
    }
}

/// Whether there is a lobby to invite people to.
#[cfg(feature = "client")]
pub(crate) fn can_invite(world: &World) -> bool {
    world.get_resource::<Lobbies>().is_some_and(|l| l.ours.is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invitations_are_found_among_other_words() {
        let find = |words: &str| invitation(words.split(' '));
        assert_eq!(find("game --windowed +connect_lobby 109775 -x"), Some(JoinTo::Lobby(109_775)));
        assert_eq!(find("+connect_steam 90071"), Some(JoinTo::Steam(90071)));
        assert_eq!(find("game +connect_lobby"), None);
        assert_eq!(find("game +connect_lobby me"), None);
    }
}
