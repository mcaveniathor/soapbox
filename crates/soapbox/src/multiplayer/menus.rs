//! The menu pages for playing online.

use std::sync::{Arc, LazyLock};

use bevy::prelude::*;
use bevy::settings::{ReflectSettingsGroup, SettingsGroup};

use super::listing::{FindMatches, Listing, Listings, QuickPlay, RunBy, can_find};
use super::session::{Host, HostOn, Join, JoinTo, LeftMatch, Match, MultiplayerSettings, Session, SessionCommands};
#[cfg(feature = "voice-chat")]
use super::voice::{Speaking, TalkWith, Voice, VoiceSettings};
use super::{Controlled, Player, Refusal};
use crate::client::{Line, LivePage, Menu, MenuAction, MenuItem, MenuItems, PauseMode};
use crate::{GameInfo, Screen};

/// What the player last entered on the online pages, kept between runs.
#[derive(Resource, SettingsGroup, Reflect, Clone, PartialEq, Default, Debug)]
#[reflect(Resource, SettingsGroup, Default)]
pub struct OnlineSettings {
    /// What to be called without Steam.
    pub name: String,
    /// The last match they hosted.
    pub match_name: String,
    /// The last address they joined.
    pub address: String,
    /// Servers to keep at the top of the list: how to join each, a space, and its name.
    pub favourites: Vec<String>,
}

/// How a favourite is written down.
fn place(to: &JoinTo) -> String {
    match to {
        JoinTo::Address(address) => format!("address:{address}"),
        #[cfg(feature = "steam")]
        JoinTo::Steam(id) => format!("steam:{id}"),
        #[cfg(feature = "steam")]
        JoinTo::Lobby(id) => format!("lobby:{id}"),
        #[allow(unreachable_patterns)]
        _ => String::new(),
    }
}

fn read_place(place: &str) -> Option<JoinTo> {
    match place.split_once(':')? {
        ("address", address) => address.parse().ok().map(JoinTo::Address),
        #[cfg(feature = "steam")]
        ("steam", id) => id.parse().ok().map(JoinTo::Steam),
        _ => None,
    }
}

/// What is filled in but shouldn't be kept.
#[derive(Resource, Default)]
struct Draft {
    host_password: String,
    join_password: String,
    /// Which of [`ways_to_host`].
    host_on: usize,
    joining: Option<JoinTo>,
}

pub(super) fn plugin(app: &mut App) {
    add_items(&mut app.world_mut().get_resource_or_init::<MenuItems>());
    #[cfg(feature = "voice-chat")]
    voice_rows(app);
    app.init_resource::<Draft>()
        .add_systems(OnEnter(Screen::Lobby), |world: &mut World| Menu::show(world, LOBBY.clone()))
        .add_systems(Update, (show_busy, show_why, pause_mode.run_if(resource_changed::<Session>), use_name).chain());
}

#[cfg(feature = "voice-chat")]
fn voice_rows(app: &mut App) {
    use crate::client::{AppClientExt, Row, Tab};
    let options = [(TalkWith::Off, "Off"), (TalkWith::Friends, "Friends"), (TalkWith::Everyone, "Everyone")];
    let row = Row::choice("Voice chat", options, |s: &mut VoiceSettings| &mut s.talk_with)
        .help("Who can hear you, and whom you hear. Never anyone you blocked on Steam.");
    app.add_settings_rows(Tab::AUDIO, [row]);
    #[cfg(feature = "audio")]
    {
        let row = Row::slider("Voices", 0.0..=1.0, 0.05, |s: &mut crate::audio::AudioSettings| &mut s.voice)
            .shown_as(|v| if v <= 0.0 { "Muted".into() } else { format!("{:.0}%", v * 100.0) })
            .inactive_when(|s| (s.master <= 0.0).then_some("Master muted"));
        app.add_settings_rows(Tab::AUDIO, [row]);
    }
}

fn add_items(items: &mut MenuItems) {
    let settings =
        |items: &[MenuItem]| items.iter().position(|i| matches!(i.action, MenuAction::Settings)).unwrap_or(items.len());
    let after_play = items.main.iter().position(|i| matches!(i.action, MenuAction::GoTo(Screen::Playing)));
    let at = after_play.map_or(0, |i| i + 1);
    items.main.insert(at, MenuItem::new("Play online", MenuAction::Live(ONLINE.clone())));
    let at = settings(&items.pause);
    items.pause.insert(
        at,
        MenuItem::new("Players", MenuAction::Live(PLAYERS.clone())).only_if(|w| w.resource::<Session>().online()),
    );
    let hosting = |w: &World| *w.resource::<Session>() == Session::Hosting;
    items.pause.push(MenuItem::run("Back to lobby", |commands| commands.end_match()).only_if(hosting));
}

type Shared = LazyLock<Arc<LivePage>>;

type GameLines = Box<dyn Fn(&World) -> Vec<Line> + Send + Sync>;
type PlayerNote = Box<dyn Fn(&World, Entity) -> Option<String> + Send + Sync>;

/// What a game adds to the lobby, such as a choice of teams or maps.
#[derive(Resource, Default)]
struct LobbyExtras {
    lines: Vec<GameLines>,
    notes: Vec<PlayerNote>,
}

/// Adding to the lobby.
pub trait AppLobbyExt {
    /// Lines below the players, such as buttons to choose something. They are
    /// asked for again whenever something may have changed.
    ///
    /// ```no_run
    /// # use soapbox::prelude::*;
    /// #[derive(Resource)]
    /// struct Map(&'static str);
    ///
    /// # fn add(app: &mut App) {
    /// app.add_lobby_lines(|world| vec![Line::text(world.resource::<Map>().0)]);
    /// # }
    /// ```
    fn add_lobby_lines(&mut self, lines: impl Fn(&World) -> Vec<Line> + Send + Sync + 'static) -> &mut Self;
    /// A word next to a [`Player`] in the lobby and the list of players, such
    /// as their team.
    fn add_player_note(&mut self, note: impl Fn(&World, Entity) -> Option<String> + Send + Sync + 'static)
    -> &mut Self;
}

impl AppLobbyExt for App {
    fn add_lobby_lines(&mut self, lines: impl Fn(&World) -> Vec<Line> + Send + Sync + 'static) -> &mut Self {
        self.world_mut().get_resource_or_init::<LobbyExtras>().lines.push(Box::new(lines));
        self
    }

    fn add_player_note(
        &mut self,
        note: impl Fn(&World, Entity) -> Option<String> + Send + Sync + 'static,
    ) -> &mut Self {
        self.world_mut().get_resource_or_init::<LobbyExtras>().notes.push(Box::new(note));
        self
    }
}

static ONLINE: Shared = LazyLock::new(|| {
    Arc::new(LivePage::new("Play online", |world| {
        let mut lines = Vec::new();
        if can_find(world) {
            lines.push(Line::button("Quick play", |commands| commands.quick_play()));
            lines.push(Line::button("Find a match", |commands| {
                commands.find_matches();
                commands.queue(|world: &mut World| Menu::show(world, FIND.clone()));
            }));
        }
        #[cfg(feature = "service")]
        lines.extend(crate::service::menus::line(world));
        if !ways_to_host(world).is_empty() {
            lines.push(Line::page("Host a match", HOST.clone()));
        }
        #[cfg(udp)]
        lines.push(Line::page("Join by address", ADDRESS.clone()));
        if world.resource::<MultiplayerSettings>().steam_name.is_empty() {
            let name = world.resource::<OnlineSettings>().name.clone();
            lines.push(
                Line::field("Your name", name, |w, text| w.resource_mut::<OnlineSettings>().name = text).hint("Player"),
            );
        }
        if !lines.iter().any(|l| l.is_button()) {
            lines.insert(0, Line::text("Start Steam, then the game, to play online."));
        }
        lines
    }))
});

/// Join, or ask for the password first.
fn join(commands: &mut Commands, to: JoinTo, password: bool) {
    commands.queue(move |world: &mut World| {
        let mut draft = world.resource_mut::<Draft>();
        draft.joining = Some(to);
        draft.join_password.clear();
        if password {
            Menu::show(world, PASSWORD.clone());
        } else {
            world.commands().join_match(Join { to, password: String::new() });
            world.flush();
        }
    });
}

static PASSWORD: Shared = LazyLock::new(|| {
    Arc::new(LivePage::new("Password", |world| {
        let draft = world.resource::<Draft>();
        let to = draft.joining;
        let password = draft.join_password.clone();
        vec![
            Line::text("This match has a password."),
            Line::field("Password", &password, |w, text| w.resource_mut::<Draft>().join_password = text).secret(),
            Line::button("Join", move |commands| {
                if let Some(to) = to {
                    commands.join_match(Join { to, password: password.clone() });
                }
            })
            .at_bottom(),
        ]
    }))
});

static FIND: Shared = LazyLock::new(|| {
    Arc::new(LivePage::new("Find a match", |world| {
        let listings = world.resource::<Listings>();
        let favourites = &world.resource::<OnlineSettings>().favourites;
        let favourites: Vec<(&str, &str)> = favourites.iter().map(|f| f.split_once(' ').unwrap_or((f, f))).collect();
        let is_favourite = |l: &Listing| favourites.iter().any(|(p, _)| *p == place(&l.to));
        let (mut kept, mut others): (Vec<&Listing>, Vec<&Listing>) = listings.all.iter().partition(|l| is_favourite(l));
        // The fullest at the top.
        kept.sort_by_key(|l| (std::cmp::Reverse(l.players), &l.name));
        others.sort_by_key(|l| (l.run_by, std::cmp::Reverse(l.players), &l.name));

        let mut lines = Vec::new();
        if listings.all.is_empty() {
            let text = if listings.searching() { "Looking for matches..." } else { "No matches right now." };
            lines.push(Line::text(text));
        }
        if !favourites.is_empty() {
            lines.push(Line::heading("Favourites"));
        }
        lines.extend(kept.iter().map(|listing| match_line(world, listing)));
        for (at, name) in &favourites {
            let answered = kept.iter().any(|l| place(&l.to) == *at);
            if let (false, Some(to)) = (answered, read_place(at)) {
                // It may still be there: a server that players join by address isn't in every list.
                lines.push(Line::button(*name, move |commands| join(commands, to, false)).note("Not listed"));
            }
        }
        let mut last = None;
        for listing in others {
            if last.replace(listing.run_by) != Some(listing.run_by) {
                lines.push(Line::heading(match listing.run_by {
                    RunBy::Official => "Official servers",
                    RunBy::Community => "Community servers",
                    RunBy::Player => "Hosted by players",
                }));
            }
            lines.push(match_line(world, listing));
        }
        lines.push(
            Line::button("Refresh", |commands| commands.find_matches()).at_bottom().disabled_if(listings.searching()),
        );
        lines
    }))
});

/// A match in the list. A server opens a page of its own, where it can become
/// a favourite.
fn match_line(world: &World, listing: &Listing) -> Line {
    let other_version = listing.version != world.resource::<GameInfo>().online_version;
    let mut notes = Vec::new();
    if other_version {
        notes.push(format!("Version {}", listing.version));
    }
    if listing.password {
        notes.push("Password".into());
    }
    notes.extend(listing.ping.map(|p| format!("{} MS", p.as_millis())));
    if listing.max_players > 0 {
        notes.push(format!("{}/{}", listing.players, listing.max_players));
    }
    // Only what can be found again can become a favourite.
    let line = if listing.run_by == RunBy::Player || place(&listing.to).is_empty() {
        let (to, password) = (listing.to, listing.password);
        Line::button(&listing.name, move |commands| join(commands, to, password))
    } else {
        let listing = listing.clone();
        Line::button(listing.name.clone(), move |commands| {
            let page = server_page(listing.clone());
            commands.queue(move |world: &mut World| Menu::show(world, page));
        })
    };
    line.note(notes.join("   ")).disabled_if(other_version || listing.full())
}

fn server_page(listing: Listing) -> Arc<LivePage> {
    let page = LivePage::new(&listing.name.clone(), move |world| {
        let place = place(&listing.to);
        let favourites = &world.resource::<OnlineSettings>().favourites;
        let kept = favourites.iter().any(|f| f.split(' ').next() == Some(&place));
        let label = if kept { "Remove from favourites" } else { "Add to favourites" };
        let entry = format!("{place} {}", listing.name);
        let toggle = move |commands: &mut Commands| {
            let (place, entry) = (place.clone(), entry.clone());
            commands.queue(move |world: &mut World| {
                let favourites = &mut world.resource_mut::<OnlineSettings>().favourites;
                favourites.retain(|f| f.split(' ').next() != Some(&place));
                if !kept {
                    favourites.push(entry);
                }
            });
        };
        let who = if listing.run_by == RunBy::Official { "An official server." } else { "A community server." };
        let (to, password) = (listing.to, listing.password);
        vec![
            Line::text(who),
            Line::button(label, toggle),
            Line::button("Join", move |commands| join(commands, to, password)).at_bottom(),
        ]
    });
    Arc::new(page.select_last())
}

/// The ways this copy could host right now, and what to call them.
fn ways_to_host(world: &World) -> Vec<(&'static str, HostOn)> {
    let mut ways = Vec::new();
    #[cfg(feature = "steam")]
    if super::steam::needs_steam(world).is_ok() {
        ways.extend([("Friends", HostOn::SteamFriends), ("Anyone", HostOn::SteamPublic)]);
    }
    if cfg!(udp) {
        ways.push(("By address", HostOn::Port(world.resource::<MultiplayerSettings>().port)));
    }
    ways
}

static HOST: Shared = LazyLock::new(|| {
    Arc::new(LivePage::new("Host a match", |world| {
        let ways = ways_to_host(world);
        let draft = world.resource::<Draft>();
        let (how, on) = ways.get(draft.host_on).copied().unwrap_or(("Nobody", HostOn::Nothing));
        let settings = world.resource::<OnlineSettings>();
        let host = Host { on, name: settings.match_name.clone(), password: draft.host_password.clone() };
        let mut lines = vec![
            Line::field("Name", &host.name, |w, text| w.resource_mut::<OnlineSettings>().match_name = text)
                .hint(world.resource::<MultiplayerSettings>().player_name()),
            Line::field("Password", &host.password, |w, text| w.resource_mut::<Draft>().host_password = text)
                .hint("None")
                .secret(),
        ];
        if ways.len() > 1 {
            let next = (draft.host_on + 1) % ways.len();
            let pick = move |commands: &mut Commands| {
                commands.queue(move |w: &mut World| w.resource_mut::<Draft>().host_on = next);
            };
            lines.push(Line::button("Who can join", pick).note(how));
        }
        lines.push(Line::button("Host", move |commands| commands.host_match(host.clone())).at_bottom());
        lines
    }))
});

#[cfg(udp)]
static ADDRESS: Shared = LazyLock::new(|| {
    Arc::new(LivePage::new("Join by address", |world| {
        let address = world.resource::<OnlineSettings>().address.clone();
        let port = world.resource::<MultiplayerSettings>().port;
        let typed = address.clone();
        vec![
            Line::field("Address", address, |w, text| w.resource_mut::<OnlineSettings>().address = text)
                .hint(format!("192.168.1.20:{port}")),
            Line::button("Join", move |commands| match super::transport::resolve(&typed, port) {
                Ok(address) => join(commands, JoinTo::Address(address), false),
                Err(why) => commands.queue(|world: &mut World| Menu::notice(world, "Join by address", why)),
            })
            .at_bottom(),
        ]
    }))
});

fn in_order(world: &World) -> Vec<(Entity, &Player, bool)> {
    let Some(mut players) = world.try_query::<(Entity, &Player, Has<Controlled>)>() else { return Vec::new() };
    let mut players: Vec<_> = players.iter(world).collect();
    players.sort_by_key(|(_, p, _)| p.slot);
    players
}

/// Everyone in the match. Each opens a page to mute them, or for the host and admins to remove them.
fn player_lines(world: &World, lobby: bool) -> Vec<Line> {
    let players = in_order(world);
    let admin = players.iter().any(|(_, p, me)| *me && p.admin);
    let players = players.into_iter().map(|(entity, player, me)| {
        let extras = world.get_resource::<LobbyExtras>();
        let own: Vec<String> = extras.iter().flat_map(|e| &e.notes).filter_map(|note| note(world, entity)).collect();
        let mut notes: Vec<&str> = own.iter().map(String::as_str).collect();
        if me {
            notes.push("You");
        }
        if player.host {
            notes.push("Host");
        } else if player.admin {
            notes.push("Admin");
        }
        if lobby && player.ready {
            notes.push("Ready");
        }
        #[cfg(feature = "service")]
        if let Some(tier) = player.profile.as_ref().and_then(|p| p.rank.tier.as_deref()) {
            notes.insert(0, tier);
        }
        #[cfg(feature = "voice-chat")]
        if world.resource::<Voice>().is_muted(player) {
            notes.push("Muted");
        } else if world.get::<Speaking>(entity).is_some() {
            notes.push("Talking");
        }
        let opens = !me && (cfg!(feature = "voice-chat") || admin && !player.admin);
        Line::button(&player.name, move |commands| {
            if opens {
                commands.queue(move |world: &mut World| Menu::show(world, player_page(entity)));
            }
        })
        .note(notes.join("   "))
    });
    players.collect()
}

static PLAYERS: Shared = LazyLock::new(|| Arc::new(LivePage::new("Players", |world| player_lines(world, false))));

fn player_page(player: Entity) -> Arc<LivePage> {
    let name = move |world: &World| world.get::<Player>(player).map(|p| p.name.clone());
    let page = LivePage::new("", move |world| {
        if name(world).is_none() {
            return vec![Line::text("They left.")];
        }
        let close = |world: &mut World| Menu::back(world);
        let mut lines = Vec::new();
        #[cfg(feature = "voice-chat")]
        if let Some(them) = world.get::<Player>(player).cloned() {
            let muted = world.resource::<Voice>().is_muted(&them);
            lines.push(Line::button(if muted { "Unmute" } else { "Mute" }, move |commands| {
                let them = them.clone();
                commands.queue(move |world: &mut World| world.resource_mut::<Voice>().mute(&them, !muted));
            }));
        }
        let admin = |p: &Player| p.admin;
        let may = in_order(world).iter().any(|(_, p, me)| *me && p.admin);
        if may && !world.get::<Player>(player).is_some_and(admin) {
            lines.push(Line::button("Remove from the match", move |commands| {
                commands.kick(player, "");
                commands.queue(close);
            }));
            lines.push(Line::button("Remove and keep out", move |commands| {
                commands.ban(player, "");
                commands.queue(close);
            }));
        }
        lines
    });
    Arc::new(page.title(move |world| name(world).unwrap_or_default()))
}

static LOBBY: Shared = LazyLock::new(|| {
    let page = LivePage::new("Lobby", |world| {
        let hosting = *world.resource::<Session>() == Session::Hosting;
        let players = in_order(world);
        let settings = world.resource::<MultiplayerSettings>();
        let max = this_match(world).map_or(settings.max_players, |m| m.max_players);
        let starts_itself = settings.start_when_full;
        let mut lines = vec![Line::text(match players.len() {
            1 if max == 2 => "Waiting for an opponent.".into(),
            n if starts_itself => format!("{n} of {max} players. It starts when everyone is here."),
            1 => format!("Waiting for players. There is room for {max}."),
            n => match players.iter().filter(|(_, p, _)| !p.host && !p.ready).count() {
                0 => format!("{n} of {max} players, everyone is ready"),
                waiting => format!("{n} of {max} players, {waiting} not ready"),
            },
        })];
        if hosting && !settings.reached_at.is_empty() {
            lines.push(Line::text(format!("Others on your network can join at {}", settings.reached_at)));
        }
        lines.extend(player_lines(world, true));
        if let Some(extras) = world.get_resource::<LobbyExtras>() {
            lines.extend(extras.lines.iter().flat_map(|more| more(world)));
        }
        #[cfg(feature = "steam")]
        if super::steam::can_invite(world) {
            use super::InviteCommands;
            lines.push(Line::button("Invite", |commands| commands.invite_friends()).at_bottom());
        }
        lines.push(Line::button("Settings", |commands| commands.queue(Menu::settings)).at_bottom());
        if starts_itself {
            // Nothing to press.
        } else if hosting {
            lines.push(Line::button("Start", |commands| commands.start_match()).at_bottom());
        } else if let Some((_, me, _)) = players.iter().find(|(_, _, me)| *me) {
            let ready = me.ready;
            let label = if ready { "Not ready" } else { "Ready" };
            lines.push(Line::button(label, move |commands| commands.set_ready(!ready)).at_bottom());
        }
        lines
    });
    let title = |world: &World| this_match(world).map_or("Lobby".into(), |m| m.name.clone());
    Arc::new(page.title(title).select_last().on_back("Leave", |commands| commands.leave_match()))
});

fn this_match(world: &World) -> Option<&Match> {
    world.try_query::<&Match>()?.iter(world).next()
}

static BUSY: Shared = LazyLock::new(|| {
    let page = LivePage::new("One moment", |world| {
        let joining = *world.resource::<Session>() == Session::Joining;
        #[cfg(feature = "service")]
        if let Some(text) = crate::service::menus::searching(world) {
            return vec![Line::text(text)];
        }
        vec![Line::text(if joining { "Joining the match..." } else { "Looking for a match..." })]
    });
    Arc::new(page.on_back("Cancel", |commands| {
        commands.remove_resource::<QuickPlay>();
        #[cfg(feature = "service")]
        crate::service::AccountCommands::stop_finding_ranked(commands);
        commands.leave_match();
    }))
});

/// Say so while the game is looking for a match or getting into one.
fn show_busy(world: &mut World, mut showing: Local<bool>) {
    let busy = match *world.resource::<Session>() {
        Session::Joining => true,
        #[cfg(feature = "service")]
        Session::None if world.contains_resource::<crate::service::RankedSearch>() => true,
        Session::None => world.contains_resource::<QuickPlay>(),
        _ => false,
    };
    // Joining from inside another match goes through the menu, which opens anew.
    let at_menu = *world.resource::<State<Screen>>().get() == Screen::Menu;
    if !at_menu {
        *showing = false;
    } else if busy != *showing {
        *showing = busy;
        if busy {
            Menu::show(world, BUSY.clone());
        } else {
            Menu::hide(world, &BUSY);
        }
    }
}

/// Back at the menu, say why.
fn show_why(
    world: &mut World,
    mut left: Local<Option<Refusal>>,
    mut seen: Local<bevy::ecs::message::MessageCursor<LeftMatch>>,
) {
    if let Some(LeftMatch(why)) = seen.read(world.resource::<Messages<LeftMatch>>()).last() {
        *left = Some(why.clone());
    }
    if left.is_none() || *world.resource::<State<Screen>>().get() != Screen::Menu {
        return;
    }
    let first_try = world.resource::<Draft>().join_password.is_empty();
    match left.take() {
        // The new rank is what they want to see.
        #[cfg(feature = "service")]
        Some(Refusal::Over) => crate::service::menus::show(world),
        // Invitations and addresses don't say beforehand that there is one.
        Some(Refusal::Password) if first_try && world.resource::<Draft>().joining.is_some() => {
            Menu::show(world, PASSWORD.clone());
        }
        Some(why) => Menu::notice(world, "Not in a match", why.to_string()),
        None => {}
    }
}

/// Nobody can stop the time of a match with others in it.
fn pause_mode(session: Res<Session>, mut mode: ResMut<PauseMode>) {
    if session.online() {
        mode.set_if_neq(PauseMode::Overlay);
    } else if *session == Session::Local && *mode == PauseMode::Overlay {
        *mode = PauseMode::Freeze;
    }
}

fn use_name(ours: Res<OnlineSettings>, mut settings: ResMut<MultiplayerSettings>) {
    if ours.is_changed() && settings.name != ours.name {
        settings.name = ours.name.clone();
    }
}
