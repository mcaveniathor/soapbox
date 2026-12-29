//! A program that runs matches without playing: no window, a settings file,
//! admins, bans and a log. The rules are the same ones the game runs.
//!
//! ```no_run
//! # use soapbox::prelude::*;
//! # mod my_game { pub fn rules(app: &mut bevy::prelude::App) {} }
//! // src/bin/server.rs
//! fn main() -> AppExit {
//!     Game::new("my_game", "My Game", env!("CARGO_PKG_VERSION"))
//!         .max_players(16)
//!         .serve(|app| {
//!             app.add_plugins(my_game::rules);
//!         })
//! }
//! ```
//!
//! Build it without the game's visual features, or Cargo compiles the
//! renderer into it. It starts in [`Screen::Playing`](crate::Screen::Playing)
//! and stays there, so rules start the next round by themselves.
//!
//! Put the types that are sent in the package's `lib.rs`, or a module of it, and
//! not in one that each program includes. Rust would see two different types,
//! and the two would think they are different versions of the game.
//!
//! The first run writes `server.toml` next to where it was started.
//! `--config other.toml` uses another file, so that one computer can run many
//! servers. While it runs, it listens to `players`, `kick NAME`, `ban NAME`
//! and `stop` on its console, and closes properly on Ctrl+C or when the system
//! asks it to.

mod config;
#[cfg(feature = "service")]
mod public;
#[cfg(feature = "steam")]
mod steam;

use std::io::BufRead;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use bevy::log::tracing_subscriber::{self, Layer};
use bevy::log::{BoxedLayer, LogPlugin};
use bevy::prelude::*;

pub use config::ServerConfig;

use crate::multiplayer::{Admins, Bans, HostOn, MultiplayerSettings, Player, Refusal, SessionCommands, host_dedicated};
use crate::{Game, GameInfo};

/// Everything there is to know about the server, for a game that wants to
/// show or use it.
#[derive(Resource, Clone, Debug, Deref)]
pub struct Server(pub ServerConfig);

/// How often the system or a person asked the program to stop.
static ASKED_TO_STOP: AtomicU8 = AtomicU8::new(0);
/// The logger is set up by a function that can't be given anything.
static LOG_FILE: OnceLock<PathBuf> = OnceLock::new();

/// Players get a moment to hear that the server is stopping.
const GOODBYE: Duration = Duration::from_millis(1500);

impl Game {
    /// Run as a dedicated server. `rules` adds what the game shares between
    /// its two programs. See [`server`](crate::server).
    pub fn serve(self, rules: impl FnOnce(&mut App)) -> AppExit {
        match serve(self, rules) {
            Ok(exit) => exit,
            Err(why) => {
                eprintln!("{why}");
                AppExit::error()
            }
        }
    }
}

/// What was asked for on the command line.
struct Args {
    config: Option<PathBuf>,
    service: bool,
    /// Whose data to delete.
    forget: Option<String>,
}

impl Args {
    /// Nothing if it only asked a question, which has been answered.
    fn read(game: &GameInfo) -> Result<Option<Self>, String> {
        let mut found = Self { config: None, service: false, forget: None };
        let mut args = std::env::args().skip(1);
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--config" => found.config = Some(args.next().ok_or("--config needs the name of a file")?.into()),
                "--forget" if cfg!(feature = "service-host") => {
                    found.forget = Some(args.next().ok_or("--forget needs to know whom")?);
                }
                "--service" if cfg!(feature = "service-host") => found.service = true,
                "--version" => {
                    println!("{}", game.version);
                    return Ok(None);
                }
                "--help" | "-h" => {
                    println!("Runs {} matches without playing.\n", game.title);
                    if cfg!(feature = "service-host") {
                        println!("  --forget WHO   Delete what the service knows about \"steam\" and a Steam ID.");
                        println!(
                            "  --service      Run the game's service instead, which your servers and players share."
                        );
                    }
                    println!("  --config FILE  Where its settings are. server.toml or service.toml, unless changed.");
                    println!("  --version      Print the game's version.");
                    return Ok(None);
                }
                _ => return Err(format!("Don't know what {arg:?} means. Try --help.")),
            }
        }
        Ok(Some(found))
    }
}

fn serve(game: Game, rules: impl FnOnce(&mut App)) -> Result<AppExit, String> {
    let Some(args) = Args::read(game.info())? else { return Ok(AppExit::Success) };
    #[cfg(feature = "service-host")]
    if let Some(who) = args.forget {
        crate::service::host::forget(&args.config.unwrap_or("service.toml".into()), &who)?;
        return Ok(AppExit::Success);
    }
    #[cfg(feature = "service-host")]
    if args.service {
        listen_for_stop()?;
        let path = args.config.unwrap_or("service.toml".into());
        #[cfg(feature = "steam")]
        let steam_app = game.steam_app().unwrap_or_default();
        #[cfg(not(feature = "steam"))]
        let steam_app = 0;
        crate::service::host::run(game.info().clone(), steam_app, &path, async {
            while !asked_to_stop() {
                tokio::time::sleep(Duration::from_millis(200)).await;
            }
        })?;
        return Ok(AppExit::Success);
    }
    let path = args.config.unwrap_or("server.toml".into());
    #[cfg(feature = "steam")]
    let app_id = game.steam_app();
    #[cfg(not(feature = "steam"))]
    let app_id: Option<u32> = None;
    let config = ServerConfig::load(&path, &game.info().title, game.most_players(), app_id.is_some())?;
    log_to(&config.log_file);
    let bans = match std::fs::read_to_string(&config.ban_file) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(format!("Can't read {}: {e}", config.ban_file.display())),
    };
    // First, because nothing may have started another thread yet.
    #[cfg(feature = "steam")]
    let steam = match app_id {
        Some(id) if config.steam => Some(steam::start(id, game.info(), &config)?),
        _ => None,
    };
    listen_for_stop()?;

    let mut app = game.max_players(config.max_players).build_server();
    let mut settings = app.world_mut().resource_mut::<MultiplayerSettings>();
    settings.password = config.password.clone();
    settings.port = config.port;
    app.insert_resource(config::read_bans(&bans)).insert_resource(Admins(config.admins.clone()));
    let on = HostOn::Port(config.port);
    #[cfg(feature = "steam")]
    let on = match steam {
        Some(steam) => {
            app.add_plugins(steam);
            HostOn::SteamServer
        }
        None => on,
    };
    #[cfg(feature = "service")]
    let on = public::start(&mut app, &config, on)?;
    rules(&mut app);
    let name = config.name.clone();
    app.insert_resource(Server(config))
        .insert_resource(Console(Mutex::new(listen())))
        .add_systems(Startup, move |world: &mut World| {
            let game = world.resource::<GameInfo>();
            info!("{} {} server", game.title, game.version);
            if let Err(why) = host_dedicated(world, on, name.clone()) {
                error!("{why}");
                world.write_message(AppExit::error());
                return;
            }
            match on {
                HostOn::Port(port) => info!("Players can join on UDP port {port}"),
                #[cfg(feature = "web")]
                HostOn::Web(port) => info!("Browsers can join on UDP port {port}"),
                _ => {}
            }
        })
        .add_systems(Update, (read_console, stop, save_bans.run_if(resource_changed::<Bans>)));
    Ok(app.run())
}

fn asked_to_stop() -> bool {
    ASKED_TO_STOP.load(Ordering::Relaxed) > 0
}

/// Hear Ctrl+C, and the system asking the program to end. Twice means now.
fn listen_for_stop() -> Result<(), String> {
    let set = ctrlc::set_handler(|| {
        if ASKED_TO_STOP.fetch_add(1, Ordering::Relaxed) > 0 {
            std::process::exit(1);
        }
    });
    set.map_err(|e| e.to_string())
}

fn log_to(path: &Path) {
    if !path.as_os_str().is_empty() {
        let _ = LOG_FILE.set(path.into());
    }
}

/// Only the log, for the service, which has no use for the rest of the engine.
#[cfg(feature = "service-host")]
pub(crate) fn start_log(path: &Path) {
    log_to(path);
    App::new().add_plugins(log_plugin());
}

/// The server's log: the usual one, and a copy in a file if there should be one.
pub(crate) fn log_plugin() -> LogPlugin {
    LogPlugin { custom_layer: log_to_file, ..crate::game::log() }
}

fn log_to_file(_: &mut App) -> Option<BoxedLayer> {
    let path = LOG_FILE.get()?;
    match std::fs::File::options().create(true).append(true).open(path) {
        Ok(file) => Some(tracing_subscriber::fmt::layer().with_ansi(false).with_writer(Mutex::new(file)).boxed()),
        Err(e) => {
            eprintln!("Can't write the log to {}: {e}", path.display());
            None
        }
    }
}

/// Lines typed into the server's console.
#[derive(Resource)]
struct Console(Mutex<Receiver<String>>);

fn listen() -> Receiver<String> {
    let (send, receive) = channel();
    // Reading blocks, and can't be interrupted. The thread ends with the program.
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            if send.send(line).is_err() {
                break;
            }
        }
    });
    receive
}

fn read_console(mut console: ResMut<Console>, players: Query<(Entity, &Player)>, mut commands: Commands) {
    let Ok(lines) = console.0.get_mut() else { return };
    for line in lines.try_iter() {
        let (word, rest) = line.trim().split_once(' ').unwrap_or((line.trim(), ""));
        match word {
            "" => {}
            "players" => {
                println!("{} playing", players.iter().len());
                for (_, player) in &players {
                    let steam = player.steam_id.map(|id| format!("  steam {id}")).unwrap_or_default();
                    println!("  {}{steam}", player.name);
                }
            }
            "kick" | "ban" => match players.iter().find(|(_, p)| p.name.eq_ignore_ascii_case(rest.trim())) {
                Some((player, _)) if word == "kick" => commands.kick(player, ""),
                Some((player, _)) => commands.ban(player, ""),
                None => println!("Nobody here is called {rest:?}. Try: players"),
            },
            "stop" => {
                ASKED_TO_STOP.store(1, Ordering::Relaxed);
            }
            _ => println!("players, kick NAME, ban NAME or stop"),
        }
    }
}

/// Say goodbye, then end the program.
fn stop(
    mut since: Local<Option<Duration>>,
    time: Res<Time<Real>>,
    players: Query<&Player>,
    mut exit: MessageWriter<AppExit>,
    mut commands: Commands,
) {
    if !asked_to_stop() {
        return;
    }
    match *since {
        None => {
            info!("Stopping");
            *since = Some(time.elapsed());
            commands.queue(|world: &mut World| {
                // Nobody else in, either.
                world.resource_mut::<MultiplayerSettings>().max_players = 0;
                crate::multiplayer::send_away(world, Refusal::Other("The server is shutting down.".into()));
            });
        }
        Some(at) if players.is_empty() && time.elapsed() > at + GOODBYE => {
            exit.write(AppExit::Success);
        }
        Some(_) => {}
    }
}

fn save_bans(bans: Res<Bans>, server: Res<Server>) {
    if bans.is_added() {
        return;
    }
    if let Err(e) = std::fs::write(&server.ban_file, config::write_bans(&bans)) {
        error!("Can't write {}: {e}", server.ban_file.display());
    }
}
