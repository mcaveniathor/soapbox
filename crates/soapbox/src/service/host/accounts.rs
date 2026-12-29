//! Signing in, profiles and the ranked queue, for players.

use std::time::{Duration, Instant};

use axum::Json;
use axum::extract::{FromRequestParts, State};
use axum::http::StatusCode;
use axum::http::request::Parts;
use bevy::log::{info, warn};
use ed25519_dalek::Signer;
use sha2::{Digest, Sha256};

use super::db::{Account, now};
use super::{Answer, Host, Shared, bearer, broken, no, queue};
use crate::service::api::{AskRanked, Holder, STEAM_IDENTITY, Search, SignIn, SignedIn, SignedProfile, to_hex};

fn hash(key: &str) -> [u8; 32] {
    Sha256::digest(key.as_bytes()).into()
}

/// The player that a request came from.
pub(super) struct Player(Account);

impl FromRequestParts<Shared> for Player {
    type Rejection = (StatusCode, String);

    async fn from_request_parts(parts: &mut Parts, host: &Shared) -> Result<Self, Self::Rejection> {
        let key = bearer(&parts.headers).unwrap_or_default();
        match host.db().by_session(&hash(key)).map_err(broken)? {
            Some(account) => Ok(Self(account)),
            None => no(StatusCode::UNAUTHORIZED, "Sign in first."),
        }
    }
}

impl Host {
    fn signed_profile(&self, account: u64) -> Result<SignedProfile, (StatusCode, String)> {
        let profile = self.db().profile(account, &self.config.tiers, self.config.placement_matches).map_err(broken)?;
        let text = serde_json::to_string(&profile).map_err(broken)?;
        let signature = to_hex(&self.signer.sign(text.as_bytes()).to_bytes());
        Ok(SignedProfile { text, signature })
    }
}

pub(super) async fn sign_in(State(host): State<Shared>, Json(proof): Json<SignIn>) -> Answer<SignedIn> {
    let (kind, id, name) = match proof {
        SignIn::Steam(ticket) => {
            let (id, name) = ask_steam(host.clone(), ticket).await?;
            ("steam", id, name)
        }
        SignIn::Test(name) if host.config.test_accounts => ("test", name.clone(), name),
        SignIn::Test(_) => return no(StatusCode::FORBIDDEN, "This service doesn't have test accounts."),
    };
    let name = crate::multiplayer::clean_name(&name);
    let account = host.db().account(kind, &id, &name).map_err(broken)?;
    let key = to_hex(&crate::multiplayer::random_key());
    host.db().start_session(&hash(&key), account).map_err(broken)?;
    Ok(Json(SignedIn { key, profile: host.signed_profile(account)? }))
}

/// How long a server with a match on it can be silent before the match is dropped.
const PATIENCE: Duration = Duration::from_secs(180);

/// Have Steam check a ticket. Returns the player's Steam ID and name.
async fn ask_steam(host: Shared, ticket: String) -> Result<(String, String), (StatusCode, String)> {
    let (key, app) = (&host.config.steam_key, host.config.steam_app);
    if key.is_empty() || app == 0 {
        return no(StatusCode::SERVICE_UNAVAILABLE, "Signing in with Steam isn't set up yet.");
    }
    // It ends up in an address, where other characters could mean something.
    if !ticket.bytes().all(|b| b.is_ascii_hexdigit()) {
        return no(StatusCode::BAD_REQUEST, "That isn't a Steam ticket.");
    }
    let steam = "https://partner.steam-api.com";
    let check = format!(
        "{steam}/ISteamUserAuth/AuthenticateUserTicket/v1/?key={key}&appid={app}&ticket={ticket}&identity={STEAM_IDENTITY}"
    );
    let answer = get(check).await?;
    let params = &answer["response"]["params"];
    let id = match params["steamid"].as_str() {
        Some(id) if params["result"] == "OK" => id.to_string(),
        _ => {
            warn!("Steam doesn't accept a ticket: {}", answer["response"]["error"]);
            return no(StatusCode::UNAUTHORIZED, "Steam couldn't confirm who you are. Restart Steam and try again.");
        }
    };
    let banned = |what: &str| params[what].as_bool() == Some(true);
    if host.config.keep_out_banned && (banned("vacbanned") || banned("publisherbanned")) {
        return no(StatusCode::FORBIDDEN, "Your Steam account is banned from ranked matches.");
    }
    let about = get(format!("{steam}/ISteamUser/GetPlayerSummaries/v2/?key={key}&steamids={id}")).await?;
    let name = about["response"]["players"][0]["personaname"].as_str().unwrap_or("Player").to_string();
    Ok((id, name))
}

async fn get(url: String) -> Result<serde_json::Value, (StatusCode, String)> {
    let answer = tokio::task::spawn_blocking(move || ehttp::fetch_blocking(&ehttp::Request::get(url)));
    // The error may name the address, which has the key in it.
    let answer = answer.await.map_err(broken)?.map_err(|_| broken("Can't reach Steam"))?;
    if !answer.ok {
        return Err(broken(format!("Steam answered {} {}", answer.status, answer.status_text)));
    }
    serde_json::from_slice(&answer.bytes).map_err(broken)
}

pub(super) async fn profile(State(host): State<Shared>, Player(account): Player) -> Answer<SignedProfile> {
    host.signed_profile(account.id).map(Json)
}

pub(super) async fn delete(State(host): State<Shared>, Player(account): Player) -> Answer<()> {
    host.queue().leave(account.id);
    host.db().delete(account.id).map_err(broken)?;
    info!("Deleted an account, because its player asked for it");
    Ok(Json(()))
}

/// Look for a ranked match, or keep looking. The search ends when the
/// questions do.
pub(super) async fn search(
    State(host): State<Shared>,
    Player(account): Player,
    Json(asked): Json<AskRanked>,
) -> Answer<Search> {
    let playing_on = |id| host.db().playing_on(id).map_err(broken);
    if let Some(server) = playing_on(account.id)? {
        let holder =
            Holder { account: account.id, steam_id: account.steam_id.unwrap_or_default(), name: account.name.clone() };
        // Not before the server knows whom to let in.
        let ready = match host.servers().get(&server) {
            Some(running) => running.playing.is_some() && running.told,
            // It may only have missed a few announcements.
            None => {
                let dropped = host.up_since.elapsed() > PATIENCE
                    && host.db().drop_old_match(server, PATIENCE.as_secs() as i64).map_err(broken)?;
                if dropped {
                    warn!("A ranked match is dropped, because its server is gone");
                }
                return Ok(Json(Search::NoServer));
            }
        };
        return if ready {
            host.pass(server, &holder).map(|pass| Json(Search::Found(pass)))
        } else {
            Ok(Json(Search::Waiting))
        };
    }
    let left = account.wait_until - now();
    if left > 0 {
        let minutes = (left + 59) / 60;
        let s = if minutes == 1 { "" } else { "s" };
        return no(
            StatusCode::FORBIDDEN,
            &format!("You left a ranked match early. You can play the next one in {minutes} minute{s}."),
        );
    }
    host.queue().ask(account.id, account.skill(), &asked.version, Instant::now());
    let short_of_servers = host.make_matches().map_err(broken)?;
    Ok(Json(if short_of_servers { Search::NoServer } else { Search::Waiting }))
}

pub(super) async fn stop_search(State(host): State<Shared>, Player(account): Player) -> Json<()> {
    host.queue().leave(account.id);
    Json(())
}

impl Host {
    /// Start every match there are people and servers for. Returns whether
    /// there weren't enough servers.
    fn make_matches(&self) -> super::db::Result<bool> {
        // Both stay locked, so that nobody and no server is given away twice.
        let mut queue = self.queue();
        let mut servers = self.servers();
        while let Some(group) = queue.group(self.config.ranked_players, Instant::now()) {
            let version = &group[0].version;
            let free =
                |s: &&mut super::Running| s.announced.ranked && s.playing.is_none() && s.announced.version == *version;
            let Some(server) = servers.values_mut().find(free) else { return Ok(true) };
            for player in &group {
                queue.leave(player.account);
            }
            let teams = queue::teams(group, self.config.ranked_teams);
            let id = self.db().start_match(server.announced.id, &teams)?;
            info!("Ranked match {id} with {} players goes to {}", teams.len(), server.announced.name);
            server.playing = Some(id);
            server.told = false;
        }
        Ok(false)
    }
}
