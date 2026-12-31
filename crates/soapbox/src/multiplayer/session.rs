//! Starting, joining and leaving matches.

use std::net::SocketAddr;
use std::sync::atomic::Ordering;
use std::time::Duration;

use bevy::prelude::*;
use lightyear::connection::client_of::ClientOf;
use lightyear::prelude::client::{Client, Connect, Connected, Disconnect, Disconnected, DisconnectedReason};
use lightyear::prelude::server::Stop;
use lightyear::prelude::*;
use lightyear::transport::plugin::TransportSystems;
use serde::{Deserialize, Serialize};

use super::messages::Ordered;
use super::players::{Goodbye, Hello, Ready, Refusal, clean_name, kick};
use super::{DIFFERENT_PROTOCOL, MessageCommands, Player, transport};
use crate::{GameInfo, Screen};

/// What this copy of the game is doing. Read it, but change it with
/// [`SessionCommands`].
#[derive(Resource, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Session {
    /// Not in a match.
    #[default]
    None,
    /// Playing alone. Starts by itself when the game enters
    /// [`Screen::Playing`] from the menu.
    Local,
    /// In charge of a match others can join, with a player of its own.
    Hosting,
    /// In charge of a match, with no player of its own.
    Dedicated,
    /// Trying to get into someone's match.
    Joining,
    /// In a match that another copy is in charge of.
    Joined,
}

impl Session {
    /// Whether this copy decides what happens.
    pub fn in_charge(self) -> bool {
        matches!(self, Session::Local | Session::Hosting | Session::Dedicated)
    }

    /// Whether other people are, or could be, in the match.
    pub fn online(self) -> bool {
        matches!(self, Session::Hosting | Session::Dedicated | Session::Joined)
    }
}

/// Run condition: this copy decides what happens. See [`Session::in_charge`].
pub fn in_charge(session: Res<Session>) -> bool {
    session.in_charge()
}

/// Run condition: other people are, or could be, in the match.
pub fn online(session: Res<Session>) -> bool {
    session.online()
}

/// What the match is and how it stands. One entity on every copy has it.
#[derive(Component, Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Match {
    /// The name shown in lists of matches.
    pub name: String,
    /// The most players that fit.
    pub max_players: usize,
    /// Whether it has started. Before that, everyone is in [`Screen::Lobby`].
    pub playing: bool,
}

/// How to join and host. Change it at any time; it counts from the next match
/// on, or for whoever joins next.
#[derive(Resource, Clone, Debug)]
pub struct MultiplayerSettings {
    /// The most players that fit in a match.
    pub max_players: usize,
    /// Start a match as soon as it is full. Off unless changed.
    pub start_when_full: bool,
    /// The name others see. Empty for the Steam name, or "Player" without Steam.
    pub name: String,
    /// Let people join a match that has started. On unless changed.
    pub join_mid_match: bool,
    /// What players have to enter to join. Empty for none.
    pub password: String,
    /// The UDP port to host on when others join by address.
    pub port: u16,
    /// Make this copy's network connection worse on purpose, to test with.
    pub bad_network: Option<super::BadNetwork>,
    /// The address of the match we host, as others on the same network can use it.
    pub(super) reached_at: String,
    pub(super) steam_id: Option<u64>,
    pub(super) steam_name: String,
}

impl Default for MultiplayerSettings {
    fn default() -> Self {
        Self {
            max_players: 8,
            start_when_full: false,
            name: String::new(),
            join_mid_match: true,
            password: String::new(),
            port: 7777,
            bad_network: None,
            reached_at: String::new(),
            steam_id: None,
            steam_name: String::new(),
        }
    }
}

impl MultiplayerSettings {
    /// The name others will see.
    pub fn player_name(&self) -> String {
        clean_name(if self.name.trim().is_empty() { &self.steam_name } else { &self.name })
    }
}

/// A match to host.
#[derive(Clone, Debug, Default)]
pub struct Host {
    /// How others reach it.
    pub on: HostOn,
    /// The name shown in lists of matches. Empty for the player's name.
    pub name: String,
    /// What players have to enter to join. Empty for none.
    pub password: String,
}

/// How others reach a match.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum HostOn {
    /// Nobody else can.
    #[default]
    Nothing,
    /// By this computer's address, on this UDP port. Needs `direct-connect`.
    Port(u16),
    /// By browsers, on this UDP port. Needs a certificate, which a dedicated
    /// server's settings are for.
    #[cfg(all(feature = "web", feature = "dedicated-server"))]
    Web(u16),
    /// Through Steam, by an invitation or a friend's profile.
    #[cfg(feature = "steam")]
    SteamFriends,
    /// Through Steam, by anyone looking for a match.
    #[cfg(feature = "steam")]
    SteamPublic,
    /// Through Steam, as a server that logged in by itself.
    #[cfg(all(feature = "steam", feature = "dedicated-server"))]
    SteamServer,
}

impl From<HostOn> for Host {
    fn from(on: HostOn) -> Self {
        Self { on, ..default() }
    }
}

/// A match to join.
#[derive(Clone, Debug)]
pub struct Join {
    /// Where it is.
    pub to: JoinTo,
    /// Its password, if it has one.
    pub password: String,
}

/// Where a match is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum JoinTo {
    /// At an address. Needs `direct-connect`.
    Address(SocketAddr),
    /// A server that the [`service`](crate::service) lists, by the number it has there.
    #[cfg(feature = "service")]
    Listed(u64),
    /// Hosted by the player with this Steam ID, or by the server that has it.
    #[cfg(feature = "steam")]
    Steam(u64),
    /// In the Steam lobby with this number.
    #[cfg(feature = "steam")]
    Lobby(u64),
}

impl From<JoinTo> for Join {
    fn from(to: JoinTo) -> Self {
        Self { to, password: String::new() }
    }
}

impl From<SocketAddr> for Join {
    fn from(address: SocketAddr) -> Self {
        JoinTo::Address(address).into()
    }
}

/// Written when a match ends without this player asking for it, such as when
/// the host leaves. The menus show the reason.
#[derive(Message, Clone, PartialEq, Eq, Debug)]
pub struct LeftMatch(pub Refusal);

/// Starting, joining and leaving matches.
pub trait SessionCommands {
    /// Host a match and go to the lobby. Leaves any other match first.
    /// Pass a [`HostOn`] or a [`Host`] with a name or password.
    fn host_match(&mut self, host: impl Into<Host>);
    /// Join a match. It takes a moment; [`Session`] says how it went, and
    /// [`LeftMatch`] why it didn't.
    /// Pass a [`JoinTo`], a [`SocketAddr`] with `direct-connect`, or a [`Join`] with a password.
    fn join_match(&mut self, join: impl Into<Join>);
    /// Leave the match, or stop trying to get in, and go back to the menu.
    fn leave_match(&mut self);
    /// Go from the lobby to [`Screen::Playing`] with everyone. Only the host can.
    fn start_match(&mut self);
    /// Bring everyone back to the lobby. Only the host can.
    fn end_match(&mut self);
    /// Say that this player is ready, or isn't after all.
    fn set_ready(&mut self, ready: bool);
    /// Put a player out. Only the host can, and admins of a dedicated server.
    fn kick(&mut self, player: Entity, reason: &str);
    /// Put a player out and don't let them back in. Only the host can, and
    /// admins of a dedicated server.
    fn ban(&mut self, player: Entity, reason: &str);
}

impl SessionCommands for Commands<'_, '_> {
    fn host_match(&mut self, host: impl Into<Host>) {
        let host = host.into();
        self.queue(move |world: &mut World| host_match(world, host));
    }
    fn join_match(&mut self, join: impl Into<Join>) {
        let join = join.into();
        self.queue(move |world: &mut World| join_match(world, join));
    }
    fn leave_match(&mut self) {
        self.queue(|world: &mut World| leave(world, None));
    }
    fn start_match(&mut self) {
        self.queue(|world: &mut World| set_playing(world, true));
    }
    fn end_match(&mut self) {
        self.queue(|world: &mut World| set_playing(world, false));
    }
    fn set_ready(&mut self, ready: bool) {
        self.send_to_server(Ready(ready));
    }
    fn kick(&mut self, player: Entity, reason: &str) {
        let reason = Refusal::Kicked(reason.into());
        self.queue(move |world: &mut World| kick(world, player, reason, false));
    }
    fn ban(&mut self, player: Entity, reason: &str) {
        let reason = Refusal::Kicked(reason.into());
        self.queue(move |world: &mut World| kick(world, player, reason, true));
    }
}

/// This copy's side of the connection: a server, a client, or for a host both.
#[derive(Component)]
struct OurEnd;

/// An end of a connection that is no longer in use, and is closed by [`hang_up`].
#[derive(Component)]
struct HangUp;

/// When to give up trying to join.
#[derive(Resource)]
struct GiveUpAt(Duration);

/// The password to say hello with.
#[derive(Resource)]
struct JoinPassword(String);

const JOIN_WITHIN: Duration = Duration::from_secs(15);

#[derive(Clone, Copy)]
#[allow(non_camel_case_types)]
pub(super) struct plugin {
    pub dedicated: bool,
}

impl Plugin for plugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Session>()
            .add_message::<LeftMatch>()
            .add_observer(say_hello)
            .add_observer(lost_connection)
            .add_systems(OnExit(Screen::Menu), play_alone)
            .add_systems(OnEnter(Screen::Menu), back_at_menu)
            .add_systems(PreUpdate, (read_goodbye, follow_host).chain().after(MessageSystems::Receive))
            .add_systems(Update, give_up)
            .add_systems(Update, start_when_full.run_if(in_state(Screen::Lobby)))
            .add_systems(First, transport::close)
            .add_systems(PostUpdate, hang_up.before(TransportSystems::Send))
            .add_systems(Last, leave_before_exit.run_if(on_message::<AppExit>));
        if self.dedicated {
            // Before the first screen is entered, so rules can check who is in charge.
            app.insert_resource(Session::Dedicated);
        }
        #[cfg(feature = "steam")]
        app.add_systems(PreStartup, |steam: Option<Res<crate::steam::Steam>>, mut s: ResMut<MultiplayerSettings>| {
            if let Some(steam) = steam {
                s.steam_name = steam.name().into();
                s.steam_id = Some(steam.id());
            }
        });
    }
}

/// Start being in charge.
fn serve(world: &mut World, session: Session, on: HostOn, name: String, playing: bool) -> Result<(), Refusal> {
    let max_players = if session == Session::Local { 1 } else { world.resource::<MultiplayerSettings>().max_players };
    *world.resource_mut::<Session>() = session;
    let server = transport::open(world, on)?;
    world.entity_mut(server).insert((OurEnd, Name::new("Server")));
    world.spawn((Match { name, max_players, playing }, Name::new("Match"), Replicate::to_clients(NetworkTarget::All)));
    if session != Session::Dedicated {
        let client = world.spawn((Client, LinkOf { endpoint: server }, OurEnd, Name::new("Own player"))).id();
        world.trigger(Connect { entity: client });
    }
    world.flush();
    Ok(())
}

/// "Play" goes straight from the menu to the game.
fn play_alone(world: &mut World) {
    if *world.resource::<Session>() == Session::None {
        let _ = serve(world, Session::Local, HostOn::Nothing, String::new(), true);
    }
}

/// Open a dedicated server. `Screen::Playing` is where it starts and stays.
#[cfg_attr(not(feature = "dedicated-server"), expect(dead_code))]
pub(crate) fn host_dedicated(world: &mut World, on: HostOn, name: String) -> Result<(), Refusal> {
    serve(world, Session::Dedicated, on, name, true)
}

/// Close it and start over, with nobody in it.
#[cfg(all(feature = "dedicated-server", feature = "web"))]
pub(crate) fn reopen_dedicated(world: &mut World, on: HostOn, name: String) -> Result<(), Refusal> {
    end(world);
    host_dedicated(world, on, name)
}

/// The game went to the menu by itself. Joining starts there, too.
fn back_at_menu(world: &mut World) {
    if *world.resource::<Session>() != Session::Joining {
        end(world);
    }
}

/// Wait at the menu while joining, also when it was an invitation that came
/// in the middle of another match.
fn go_to_menu(world: &mut World) {
    if *world.resource::<State<Screen>>().get() != Screen::Menu {
        world.resource_mut::<NextState<Screen>>().set(Screen::Menu);
    }
}

fn host_match(world: &mut World, host: Host) {
    end(world);
    let mut settings = world.resource_mut::<MultiplayerSettings>();
    settings.password = host.password;
    let name = if host.name.is_empty() { settings.player_name() } else { host.name };
    let reached_at = transport::reached_at(host.on);
    world.resource_mut::<MultiplayerSettings>().reached_at = reached_at;
    match serve(world, Session::Hosting, host.on, name, false) {
        Ok(()) => {
            world.resource_mut::<NextState<Screen>>().set(Screen::Lobby);
            #[cfg(feature = "steam")]
            super::steam::create_lobby(world, host.on);
        }
        Err(why) => leave(world, Some(why)),
    }
}

fn start_joining(world: &mut World, password: String) {
    end(world);
    DIFFERENT_PROTOCOL.store(false, Ordering::Relaxed);
    *world.resource_mut::<Session>() = Session::Joining;
    let now = world.resource::<Time<Real>>().elapsed();
    world.insert_resource(GiveUpAt(now + JOIN_WITHIN));
    world.insert_resource(JoinPassword(password));
    go_to_menu(world);
}

fn join_match(world: &mut World, join: Join) {
    start_joining(world, join.password);
    #[cfg(feature = "steam")]
    if let JoinTo::Lobby(id) = join.to {
        if let Err(why) = super::steam::enter_lobby(world, id) {
            leave(world, Some(why));
        }
        return;
    }
    #[cfg(feature = "service")]
    if let JoinTo::Listed(server) = join.to {
        if let Err(why) = crate::service::ask_pass(world, server) {
            leave(world, Some(why));
        }
        return;
    }
    connect(world, join.to);
}

/// The service found a ranked match.
#[cfg(feature = "service")]
pub(crate) fn join_ranked(world: &mut World, pass: crate::service::api::Pass) {
    start_joining(world, String::new());
    join_with_pass(world, Ok(pass));
}

/// The service answered. That may be after the player changed their mind.
#[cfg(feature = "service")]
pub(crate) fn join_with_pass(world: &mut World, pass: Result<crate::service::api::Pass, Refusal>) {
    if *world.resource::<Session>() != Session::Joining {
        return;
    }
    let client = match pass {
        #[cfg(feature = "steam")]
        Ok(crate::service::api::Pass::Steam(id)) => return connect(world, JoinTo::Steam(id)),
        Ok(pass) => transport::connect_with_pass(world, pass),
        Err(why) => Err(why),
    };
    match client {
        Ok(client) => start_client(world, client),
        Err(why) => leave(world, Some(why)),
    }
}

fn start_client(world: &mut World, client: Entity) {
    world.entity_mut(client).insert((OurEnd, Client, ReplicationReceiver, Name::new("Client")));
    world.flush();
    world.trigger(Connect { entity: client });
    world.flush();
}

/// Open the connection to a match, once it's known where that is.
pub(super) fn connect(world: &mut World, to: JoinTo) {
    match transport::connect(world, to) {
        Ok(client) => {
            start_client(world, client);
            #[cfg(feature = "steam")]
            super::steam::say_where(world, to);
        }
        Err(why) => leave(world, Some(why)),
    }
}

/// End the session and return to the menu, saying why unless the player asked.
pub(super) fn leave(world: &mut World, why: Option<Refusal>) {
    if *world.resource::<Session>() == Session::None {
        return;
    }
    let joining = *world.resource::<Session>() == Session::Joining;
    end(world);
    if let Some(why) = why {
        if joining && super::listing::try_another(world) {
            info!("Couldn't join: {why}");
            return;
        }
        info!("Left the match: {why}");
        world.write_message(LeftMatch(why));
    }
    go_to_menu(world);
}

/// Close every connection and forget the match.
fn end(world: &mut World) {
    let session = std::mem::take(&mut *world.resource_mut::<Session>());
    if session == Session::None {
        return;
    }
    #[cfg(feature = "service")]
    crate::service::forget_pass(world);
    #[cfg(feature = "steam")]
    super::steam::leave_lobby(world);
    let ends: Vec<Entity> = world.query_filtered::<Entity, With<OurEnd>>().iter(world).collect();
    for end in ends {
        world.entity_mut(end).remove::<OurEnd>().insert(HangUp);
    }
    let gone: Vec<Entity> = world.query_filtered::<Entity, Or<(With<Match>, With<Player>)>>().iter(world).collect();
    for entity in gone {
        world.despawn(entity);
    }
    world.flush();
}

/// Close the connections that [`end`] is done with. This is just before
/// Lightyear sends, because a goodbye that is written at any other time can be
/// lost: when a server stops, its connections are despawned at the next state
/// transition, with all that they still had to send. The others would then wait
/// until the connection times out.
fn hang_up(world: &mut World) {
    let ends: Vec<(Entity, bool)> = world.query_filtered::<(Entity, Has<Server>), With<HangUp>>().iter(world).collect();
    for (end, server) in ends {
        if server {
            world.trigger(Stop { entity: end });
        } else {
            world.trigger(Disconnect { entity: end });
        }
        world.flush();
        // It still has to say goodbye to the other side, which happens at the end of the frame.
        if let Ok(mut end) = world.get_entity_mut(end) {
            end.remove::<HangUp>().insert(transport::Closing::default());
        }
    }
}

/// Quitting the game leaves the match, and there is no next frame to say so in.
fn leave_before_exit(world: &mut World) {
    end(world);
    if world.query_filtered::<(), With<HangUp>>().iter(world).next().is_some() {
        // This hangs up and sends. Nobody sees what else it does.
        world.run_schedule(PostUpdate);
    }
}

fn set_playing(world: &mut World, playing: bool) {
    if *world.resource::<Session>() != Session::Hosting {
        return;
    }
    let mut matches = world.query::<&mut Match>();
    for mut m in matches.iter_mut(world) {
        m.playing = playing;
    }
    let mut players = world.query::<&mut Player>();
    for mut player in players.iter_mut(world) {
        player.ready = false;
    }
    world.resource_mut::<NextState<Screen>>().set(if playing { Screen::Playing } else { Screen::Lobby });
}

fn start_when_full(
    settings: Res<MultiplayerSettings>,
    session: Res<Session>,
    players: Query<(), With<Player>>,
    mut commands: Commands,
) {
    if settings.start_when_full && *session == Session::Hosting && players.iter().len() >= settings.max_players {
        commands.start_match();
    }
}

/// The connection is there; ask to be let in.
fn say_hello(
    link: On<Add<Connected>>,
    mut ours: Query<&mut MessageSender<Hello>, (With<OurEnd>, Without<ClientOf>)>,
    settings: Res<MultiplayerSettings>,
    game: Res<GameInfo>,
    password: Option<Res<JoinPassword>>,
    #[cfg(feature = "service")] account: Option<Res<crate::service::Account>>,
) {
    if let Ok(mut sender) = ours.get_mut(link.entity) {
        let password = password.map(|p| p.0.clone()).unwrap_or_default();
        let hello = Hello {
            version: game.online_version.clone(),
            name: settings.player_name(),
            password,
            #[cfg(feature = "service")]
            profile: account.as_ref().and_then(|a| a.signed().cloned()),
        };
        sender.send::<Ordered>(hello);
    }
}

fn read_goodbye(mut links: Query<&mut MessageReceiver<Goodbye>, With<OurEnd>>, mut commands: Commands) {
    for mut receiver in &mut links {
        if let Some(Goodbye(why)) = receiver.receive().next() {
            commands.queue(move |world: &mut World| leave(world, Some(why)));
        }
    }
}

/// Get in, and go to whichever screen the match is on.
fn follow_host(
    mut session: ResMut<Session>,
    matches: Query<Ref<Match>>,
    me: Query<(), (With<Player>, With<Controlled>)>,
    screen: Res<State<Screen>>,
    mut next: ResMut<NextState<Screen>>,
) {
    let Ok(m) = matches.single() else { return };
    let wanted = if m.playing { Screen::Playing } else { Screen::Lobby };
    match *session {
        Session::Joining if !me.is_empty() => {
            *session = Session::Joined;
            info!("Joined {:?}", m.name);
            next.set(wanted);
        }
        Session::Joined if m.is_changed() && *screen.get() != wanted => next.set(wanted),
        _ => {}
    }
}

fn give_up(session: Res<Session>, at: Option<Res<GiveUpAt>>, time: Res<Time<Real>>, mut commands: Commands) {
    if *session != Session::Joining {
        return;
    }
    let left = at.map_or(Duration::ZERO, |at| at.0.saturating_sub(time.elapsed()));
    let why = if left.is_zero() {
        "Couldn't reach the host."
    } else if DIFFERENT_PROTOCOL.load(Ordering::Relaxed) && left + Duration::from_secs(3) < JOIN_WITHIN {
        // The host's own answer names its version, so it gets a moment to arrive.
        "The host's copy of the game is different from yours."
    } else {
        return;
    };
    commands.queue(move |world: &mut World| leave(world, Some(Refusal::Other(why.into()))));
}

fn lost_connection(
    link: On<Add<Disconnected>>,
    ours: Query<&Disconnected, (With<OurEnd>, Without<ClientOf>)>,
    session: Res<Session>,
    mut commands: Commands,
) {
    let Ok(Disconnected { reason }) = ours.get(link.entity) else { return };
    let why = match (*session, reason) {
        (Session::Joining, _) => "Couldn't reach the host.",
        (Session::Joined, DisconnectedReason::ByPeer(_) | DisconnectedReason::LinkFailed(UnlinkReason::ByPeer(_))) => {
            "The host ended the match."
        }
        (Session::Joined, _) => "The connection to the host was lost.",
        _ => return,
    };
    commands.queue(move |world: &mut World| leave(world, Some(Refusal::Other(why.into()))));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_port_and_an_address_need_no_name_or_password() {
        let address = SocketAddr::from(([127, 0, 0, 1], 7000));
        let on = HostOn::Port(address.port());
        let host = Host::from(on);
        assert_eq!(host.on, on);
        assert!(host.name.is_empty() && host.password.is_empty());

        let to = JoinTo::Address(address);
        for join in [Join::from(address), Join::from(to)] {
            assert_eq!(join.to, to);
            assert!(join.password.is_empty());
        }
    }
}
