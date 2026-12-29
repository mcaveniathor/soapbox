//! The service itself: a small web server beside your match servers. It never
//! runs a match.

mod accounts;
mod config;
mod db;
mod queue;

use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use axum::extract::{ConnectInfo, DefaultBodyLimit, FromRequestParts, State};
use axum::http::request::Parts;
use axum::http::{HeaderMap, StatusCode, header};
use axum::routing::{get, post};
use axum::{Json, Router};
use bevy::log::{info, warn};
use lightyear::netcode::ConnectToken;
use tower_http::cors::{Any, CorsLayer};
use tower_http::services::ServeDir;

use super::announce;
use super::api::{Announcement, AskPass, Holder, Listed, Orders, Pass, Reach, Report, WebAddress, to_hex};
use crate::GameInfo;
use config::ServiceConfig;
use db::Db;
use queue::Queue;

/// How long a pass is good for.
const PASS_SECONDS: i32 = 30;
/// How long netcode waits for the other side before it gives up.
const SILENCE_SECONDS: i32 = 5;

/// An answer, or why not, in words for the player.
type Answer<T> = Result<Json<T>, (StatusCode, String)>;

fn no<T>(status: StatusCode, why: &str) -> Result<T, (StatusCode, String)> {
    Err((status, why.into()))
}

/// Something is wrong with the service itself. The details go in the log.
fn broken(why: impl std::fmt::Display) -> (StatusCode, String) {
    bevy::log::error!("{why}");
    (StatusCode::INTERNAL_SERVER_ERROR, "Something went wrong.".into())
}

/// A server that is running right now.
struct Running {
    announced: Announcement,
    /// Which key it used.
    owner: String,
    addresses: Vec<SocketAddr>,
    heard: Instant,
    /// The ranked match it has to play.
    playing: Option<u64>,
    /// Whether it knows.
    told: bool,
}

struct Host {
    config: ServiceConfig,
    game: GameInfo,
    signer: ed25519_dalek::SigningKey,
    up_since: Instant,
    // Whoever needs several of these takes them in this order.
    queue: Mutex<Queue>,
    servers: Mutex<HashMap<u64, Running>>,
    db: Mutex<Db>,
}

impl Host {
    fn db(&self) -> MutexGuard<'_, Db> {
        self.db.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn queue(&self) -> MutexGuard<'_, Queue> {
        self.queue.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The servers that still answer.
    fn servers(&self) -> MutexGuard<'_, HashMap<u64, Running>> {
        let mut servers = self.servers.lock().unwrap_or_else(|e| e.into_inner());
        servers.retain(|_, s| {
            let alive = s.heard.elapsed() < announce::EVERY * 3;
            if !alive {
                info!("{} ({}) is gone", s.announced.name, s.owner);
            }
            alive
        });
        servers
    }
}

type Shared = Arc<Host>;

/// Run until the program is asked to stop.
pub(crate) fn run(game: GameInfo, steam_app: u32, path: &Path, stop: impl Future<Output = ()>) -> Result<(), String> {
    let config = ServiceConfig::load(path, steam_app)?;
    crate::server::start_log(&config.log_file);
    let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build().map_err(|e| e.to_string())?;
    runtime.block_on(async move {
        let listen = config.listen;
        let file = config.database.display();
        let db = Db::open(&config.database).map_err(|e| format!("Can't open {file}: {e}"))?;
        let secret =
            db.secret("signing", crate::multiplayer::random_key).map_err(|e| format!("Can't use {file}: {e}"))?;
        let signer = ed25519_dalek::SigningKey::from_bytes(&secret);
        let host = Arc::new(Host {
            config,
            game,
            signer,
            up_since: Instant::now(),
            queue: Mutex::default(),
            servers: Mutex::default(),
            db: db.into(),
        });
        let listener = tokio::net::TcpListener::bind(listen).await.map_err(|e| format!("Can't use {listen}: {e}"))?;
        info!("{} {} service at http://{listen}", host.game.title, host.game.version);
        info!("Its public key is {}", to_hex(host.signer.verifying_key().as_bytes()));
        if host.config.test_accounts {
            warn!("test_accounts is on: anyone can sign in as anyone");
        }
        tokio::spawn(back_up(host.clone()));
        let app = routes(host).into_make_service_with_connect_info::<SocketAddr>();
        tokio::select! {
            ended = axum::serve(listener, app) => ended.map_err(|e| e.to_string()),
            () = stop => {
                info!("Stopping");
                Ok(())
            }
        }
    })
}

fn routes(host: Shared) -> Router {
    let mut routes = Router::new()
        .route("/servers", get(list))
        .route("/pass", post(pass))
        .route("/sign-in", post(accounts::sign_in))
        .route("/profile", get(accounts::profile))
        .route("/profile/delete", post(accounts::delete))
        .route("/ranked/search", post(accounts::search))
        .route("/ranked/stop", post(accounts::stop_search))
        .route("/server/announce", post(hear))
        .route("/server/report", post(finish));
    if !host.config.web_folder.as_os_str().is_empty() {
        routes = routes.fallback_service(ServeDir::new(&host.config.web_folder));
    }
    routes
        // The page may be somewhere else, such as on itch.io. Nothing here
        // depends on cookies, so other sites can't act for a player.
        .layer(
            CorsLayer::new()
                .allow_origin(Any)
                .allow_methods(Any)
                .allow_headers([header::AUTHORIZATION, header::CONTENT_TYPE]),
        )
        .layer(DefaultBodyLimit::max(64 * 1024))
        .with_state(host)
}

/// The secret that came with a request.
fn bearer(headers: &HeaderMap) -> Option<&str> {
    headers.get(header::AUTHORIZATION)?.to_str().ok()?.strip_prefix("Bearer ")
}

/// Takes the same time however much of it is right.
fn same_secret(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |different, (a, b)| different | (a ^ b)) == 0
}

/// Proof that a request came from one of your servers: the name of its key.
struct YourServer(String);

impl FromRequestParts<Shared> for YourServer {
    type Rejection = (StatusCode, String);

    async fn from_request_parts(parts: &mut Parts, host: &Shared) -> Result<Self, Self::Rejection> {
        let key = bearer(&parts.headers).unwrap_or_default();
        let found = host.config.server_keys.iter().find(|(_, k)| same_secret(k, key));
        match found {
            Some((name, _)) => Ok(Self(name.clone())),
            None => {
                warn!("A request for {} came without a server's key", parts.uri.path());
                no(StatusCode::UNAUTHORIZED, "This needs a server's key.")
            }
        }
    }
}

/// The address a request came from. A web server in front of this one says it
/// in a header, which only counts if it's on this computer or its own network.
fn came_from(peer: SocketAddr, headers: &HeaderMap) -> IpAddr {
    let ip = peer.ip().to_canonical();
    let nearby = match ip {
        IpAddr::V4(ip) => ip.is_loopback() || ip.is_private(),
        IpAddr::V6(ip) => ip.is_loopback() || ip.is_unique_local(),
    };
    let forwarded = headers.get("x-forwarded-for").and_then(|h| h.to_str().ok());
    let forwarded = forwarded.and_then(|h| h.rsplit(',').next()?.trim().parse().ok());
    forwarded.filter(|_| nearby).unwrap_or(ip)
}

async fn hear(
    State(host): State<Shared>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    YourServer(owner): YourServer,
    headers: HeaderMap,
    Json(mut announced): Json<Announcement>,
) -> Answer<Orders> {
    let mut addresses = Vec::new();
    if let Reach::Address { host: name, port, .. } | Reach::Web { host: name, port, .. } = &mut announced.reach {
        if name.is_empty() {
            *name = came_from(peer, &headers).to_string();
        }
        let found = tokio::net::lookup_host((name.as_str(), *port)).await;
        addresses = found.map(Iterator::collect).unwrap_or_default();
        // Servers listen on IPv4.
        addresses.retain(SocketAddr::is_ipv4);
        if addresses.is_empty() {
            return no(StatusCode::BAD_REQUEST, &format!("There is no IPv4 address for {name}."));
        }
    }
    let id = announced.id;
    let mut servers = host.servers();
    // The database knows best, also after either side was restarted.
    let ranked = if announced.ranked { host.db().match_on(id).map_err(broken)? } else { None };
    let playing = ranked.as_ref().map(|m| m.id);
    let running = Running { announced, owner, addresses, heard: Instant::now(), playing, told: true };
    if !servers.contains_key(&id) {
        info!("{} ({}) is running", running.announced.name, running.owner);
    }
    servers.insert(id, running);
    Ok(Json(Orders { ranked }))
}

/// A ranked match has ended.
async fn finish(State(host): State<Shared>, YourServer(owner): YourServer, Json(report): Json<Report>) -> Answer<()> {
    let mut servers = host.servers();
    if host.db().finish_match(&report).map_err(broken)? {
        info!("Ranked match {} is over ({owner})", report.id);
    }
    for server in servers.values_mut().filter(|s| s.playing == Some(report.id)) {
        server.playing = None;
    }
    Ok(Json(()))
}

/// Copy the database now and then.
async fn back_up(host: Shared) {
    let folder = host.config.backup_folder.clone();
    if folder.as_os_str().is_empty() {
        return;
    }
    loop {
        let (host, folder) = (host.clone(), folder.clone());
        let every = Duration::from_secs_f64(host.config.backup_hours * 3600.0);
        let done = tokio::task::spawn_blocking(move || copy_database(&host, &folder)).await;
        match done.map_err(|e| e.to_string()).flatten() {
            Ok(to) => info!("Copied the database to {}", to.display()),
            Err(why) => bevy::log::error!("Can't copy the database: {why}"),
        }
        tokio::time::sleep(every).await;
    }
}

fn copy_database(host: &Host, folder: &Path) -> Result<PathBuf, String> {
    std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    // Names that sort by age.
    let to = folder.join(format!("service-{:012}.db", db::now()));
    // Its own connection, so that players don't have to wait for it.
    let copy = Db::open(&host.config.database).and_then(|db| db.back_up(&to));
    copy.map_err(|e| e.to_string())?;
    let files = std::fs::read_dir(folder).map_err(|e| e.to_string())?.filter_map(|f| Some(f.ok()?.path()));
    let ours = |f: &PathBuf| {
        f.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("service-") && n.ends_with(".db"))
    };
    let mut files: Vec<PathBuf> = files.filter(ours).collect();
    files.sort();
    for old in files.iter().rev().skip(host.config.backups.max(1)) {
        std::fs::remove_file(old).map_err(|e| e.to_string())?;
    }
    Ok(to)
}

/// Delete a player's data for someone who asked for it in another way than
/// in the game. `who` is `steam` and their Steam ID.
pub(crate) fn forget(path: &Path, who: &str) -> Result<(), String> {
    let config = ServiceConfig::load(path, 0)?;
    let (kind, key) = who.trim().split_once(' ').ok_or("Say who, like this: --forget \"steam 90071992547409920\"")?;
    let db = Db::open(&config.database).map_err(|e| e.to_string())?;
    match db.delete_by_key(kind, key.trim()).map_err(|e| e.to_string())? {
        true => {
            println!("Deleted. Copies in {} still have it until they are replaced.", config.backup_folder.display())
        }
        false => println!("There is nothing about {who}."),
    }
    Ok(())
}

async fn list(State(host): State<Shared>) -> Json<Vec<Listed>> {
    let servers = host.servers();
    let mut list: Vec<Listed> = servers
        .values()
        // Those are only for the queue.
        .filter(|s| !s.announced.ranked)
        .map(|Running { announced: a, .. }| Listed {
            id: a.id,
            name: a.name.clone(),
            version: a.version.clone(),
            players: a.players,
            max_players: a.max_players,
            password: a.password,
        })
        .collect();
    list.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
    Json(list)
}

async fn pass(State(host): State<Shared>, Json(asked): Json<AskPass>) -> Answer<Pass> {
    if host.servers().get(&asked.server).is_some_and(|s| s.announced.ranked) {
        return no(StatusCode::FORBIDDEN, "That server is for ranked matches.");
    }
    host.pass(asked.server, &Holder::default()).map(Json)
}

impl Host {
    /// Write a pass for a server.
    fn pass(&self, server: u64, holder: &Holder) -> Result<Pass, (StatusCode, String)> {
        let servers = self.servers();
        let Some(running) = servers.get(&server) else {
            return no(StatusCode::NOT_FOUND, "That server isn't running anymore.");
        };
        let (key, web) = match &running.announced.reach {
            Reach::Steam(id) => return Ok(Pass::Steam(*id)),
            Reach::Address { key, .. } => (*key, None),
            Reach::Web { host, port, key, certificate } => {
                (*key, Some(WebAddress { url: format!("https://{host}:{port}"), certificate: certificate.clone() }))
            }
        };
        // Netcode takes this many addresses at most.
        let addresses = &running.addresses[..running.addresses.len().min(4)];
        let id = u64::from_le_bytes(crate::multiplayer::random_key()[..8].try_into().map_err(broken)?);
        let token = ConnectToken::build(addresses, crate::multiplayer::protocol_id(&self.game.id), id, key)
            .expire_seconds(PASS_SECONDS)
            .timeout_seconds(SILENCE_SECONDS)
            .user_data(holder.write())
            .generate()
            .map_err(broken)?;
        let token = token.try_into_bytes().map_err(broken)?;
        Ok(Pass::Token { token: to_hex(&token), web })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_nearby_web_server_can_say_who_asked() {
        let mut headers = HeaderMap::new();
        headers.insert("x-forwarded-for", "198.51.100.1, 203.0.113.7".parse().unwrap());
        let from = |peer: &str| came_from(peer.parse().unwrap(), &headers).to_string();
        assert_eq!(from("127.0.0.1:9"), "203.0.113.7");
        assert_eq!(from("[::ffff:10.0.0.2]:9"), "203.0.113.7");
        assert_eq!(from("192.0.2.4:9"), "192.0.2.4");
    }

    #[test]
    fn secrets_have_to_match_completely() {
        assert!(same_secret("abc", "abc"));
        assert!(!same_secret("abc", "abd") && !same_secret("abc", "ab") && !same_secret("abc", ""));
    }
}
