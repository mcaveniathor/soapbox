//! Who is playing: letting them in, and putting them out.

use std::collections::HashMap;
use std::fmt;
use std::net::IpAddr;
use std::time::Duration;

use bevy::prelude::*;
use lightyear::connection::client::{Connected, Disconnecting};
use lightyear::connection::client_of::{ClientOf, SkipNetcode};
use lightyear::connection::host::HostClient;
use lightyear::prelude::*;
use serde::{Deserialize, Serialize};

use super::messages::Ordered;
use super::session::{Match, MultiplayerSettings, Session};
use crate::GameInfo;
use crate::gameplay::PlayerOwned;

/// Someone in the match, on every copy of the game. The entity stays for as
/// long as they are connected. Your own also has [`Controlled`].
#[derive(Component, Serialize, Deserialize, Clone, PartialEq, Debug, Reflect)]
#[reflect(Component)]
pub struct Player {
    /// Identifies their connection.
    pub id: PeerId,
    /// The name to show. Players choose their own, so it isn't proof of who they are.
    pub name: String,
    /// Their account with the game's [`service`](crate::service), if they
    /// joined with one.
    pub account: Option<u64>,
    /// Their rank and unlocks, if the game's service vouches for them.
    #[cfg(feature = "service")]
    pub profile: Option<crate::service::Profile>,
    /// Their Steam ID, if Steam or the service vouches for it.
    pub steam_id: Option<u64>,
    /// A number from 0 that no one else in the match has, for colours and starting places.
    pub slot: usize,
    /// Whether they said they're ready, in the lobby.
    pub ready: bool,
    /// Whether the match runs on their copy of the game.
    pub host: bool,
    /// Whether they may remove other players.
    pub admin: bool,
    /// Their connection, on the copy in charge.
    #[serde(skip)]
    pub(crate) link: Option<Entity>,
}

impl PlayerOwned for Player {
    fn player_slot(&self) -> usize {
        self.slot
    }
}

/// Find the first object belonging to this player. Supply a filtered query
/// if a player can own more than one object of this kind.
pub fn find_owned<'a, T: PlayerOwned + 'a>(
    player: &Player,
    objects: impl IntoIterator<Item = (Entity, &'a T)>,
) -> Option<(Entity, &'a T)> {
    objects.into_iter().find(|(_, object)| object.belongs_to(player))
}

/// Look up a character by the sender of a [`FromPlayer`](super::FromPlayer) message.
/// Use this when each player has one character of type `T`.
#[derive(bevy::ecs::system::SystemParam)]
pub struct OwnedEntities<'w, 's, T: Component + PlayerOwned> {
    players: Query<'w, 's, &'static Player>,
    objects: Query<'w, 's, (Entity, &'static T)>,
}

impl<T: Component + PlayerOwned> OwnedEntities<'_, '_, T> {
    /// The first matching object, or `None` if the player or object is gone.
    pub fn for_player(&self, player: Entity) -> Option<(Entity, &T)> {
        find_owned(self.players.get(player).ok()?, self.objects)
    }
}

impl Player {
    /// Components for something this player moves: everyone sees it, their own
    /// copy moves it without waiting for the network, and it goes away when
    /// they leave. For use on the copy in charge.
    pub fn owns(&self) -> impl Bundle {
        (
            Replicate::to_clients(NetworkTarget::All),
            PredictionTarget::to_clients(NetworkTarget::Single(self.id)),
            InterpolationTarget::to_clients(NetworkTarget::AllExceptSingle(self.id)),
            ControlledBy { owner: self.link.unwrap_or(Entity::PLACEHOLDER), lifetime: Lifetime::default() },
        )
    }
}

/// Triggered on the copy in charge for everyone who is in the match when it
/// starts, and for whoever joins it later: give them something to play with.
/// [`spawn_for_player`](crate::PlayCommands::spawn_for_player) takes care of ownership
/// and removes it when the match ends.
#[derive(Event, Clone, Debug)]
pub struct PlayerEnters {
    /// The entity with [`Player`].
    pub entity: Entity,
    /// Who it is.
    pub player: Player,
}

/// Has had its [`PlayerEnters`].
#[derive(Component)]
pub(crate) struct Entered;

fn enter(
    new: Query<(Entity, &Player), Without<Entered>>,
    session: Res<Session>,
    screen: Res<State<crate::Screen>>,
    mut commands: Commands,
) {
    if !session.in_charge() || *screen.get() != crate::Screen::Playing {
        return;
    }
    let mut new: Vec<_> = new.iter().collect();
    new.sort_by_key(|(_, p)| p.slot);
    for (entity, player) in new {
        commands.entity(entity).insert(Entered);
        commands.trigger(PlayerEnters { entity, player: player.clone() });
    }
}

fn match_over(players: Query<Entity, With<Entered>>, mut commands: Commands) {
    for player in &players {
        commands.entity(player).remove::<Entered>();
    }
}

/// Why someone couldn't join, or had to leave.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub enum Refusal {
    /// The two copies of the game have different versions. Holds the host's.
    Version(String),
    /// There are as many players as fit.
    Full,
    /// The password was wrong, or missing.
    Password,
    /// They were banned.
    Banned,
    /// The match has started, and this game doesn't let people join late.
    Started,
    /// Someone put them out, for this reason if any was given.
    Kicked(String),
    /// The ranked match is over, and everyone goes home.
    Over,
    /// Another reason, from the game or the server.
    Other(String),
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Refusal::Version(theirs) => write!(f, "The host plays version {theirs}. Update the game to join."),
            Refusal::Full => write!(f, "The match is full."),
            Refusal::Password => write!(f, "That password isn't right."),
            Refusal::Banned => write!(f, "You're banned from this server."),
            Refusal::Started => write!(f, "The match has already started."),
            Refusal::Kicked(why) if why.is_empty() => write!(f, "You were removed from the match."),
            Refusal::Kicked(why) => write!(f, "You were removed from the match: {why}"),
            Refusal::Over => write!(f, "The match is over."),
            Refusal::Other(why) => write!(f, "{why}"),
        }
    }
}

/// Who may not join. Kept until the game closes; a dedicated server keeps its
/// own in a file.
#[derive(Resource, Default, Clone, PartialEq, Eq, Debug)]
pub struct Bans(pub Vec<Ban>);

/// Someone who may not join.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Ban {
    /// How to recognise them.
    pub who: Who,
    /// Their name and what they did, for people to read.
    pub about: String,
}

/// How to recognise someone who comes back.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Who {
    /// By their Steam ID, which Steam vouches for.
    Steam(u64),
    /// By their internet address, which others in their home share.
    Address(IpAddr),
}

/// The Steam IDs of players who may remove others from a dedicated server.
#[derive(Resource, Default, Clone, Debug)]
pub struct Admins(pub Vec<u64>);

/// From an admin who plays on a dedicated server.
#[derive(Serialize, Deserialize, Clone, Copy, Debug)]
pub(super) struct Remove {
    pub player: PeerId,
    pub ban: bool,
}

/// Written on the copy in charge when it puts someone out.
#[derive(Message, Clone, Debug)]
pub struct Kicked {
    /// Who it was.
    pub player: Player,
    /// Why.
    pub reason: Refusal,
}

/// The first thing a player says.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub(super) struct Hello {
    pub version: String,
    pub name: String,
    pub password: String,
    #[cfg(feature = "service")]
    pub profile: Option<crate::service::api::SignedProfile>,
}

/// The last thing the copy in charge says.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub(super) struct Goodbye(pub Refusal);

/// From a player in the lobby.
#[derive(Serialize, Deserialize, Clone, Copy, Debug)]
pub(super) struct Ready(pub bool);

/// Who someone is, on the word of the service that wrote their pass.
#[derive(Component, Clone, Default)]
struct Vouched {
    account: Option<u64>,
    steam_id: Option<u64>,
    /// Empty for guests, who pick one themselves.
    name: String,
}

/// A connection that hasn't said hello yet, and until when it may.
#[derive(Component)]
struct Knocking(Duration);

/// A connection that was told to go, and when to stop waiting for it to.
#[derive(Component)]
pub(super) struct Leaving(Duration);

const HELLO_WITHIN: Duration = Duration::from_secs(10);
/// Long enough for the message that says why to arrive, even if it is lost once or twice.
const LEAVE_WITHIN: Duration = Duration::from_secs(1);

pub(super) fn plugin(app: &mut App) {
    // The library's own come before the game's, so they still make sense
    // between two versions of a game.
    app.register_message::<Hello>().add_direction(NetworkDirection::ClientToServer);
    app.register_message::<Goodbye>().add_direction(NetworkDirection::ServerToClient);
    app.component::<Player>().replicate();
    app.component::<Match>().replicate();
    super::AppMessageExt::add_player_message::<Ready>(app);
    super::AppMessageExt::add_player_message::<Remove>(app);
    #[cfg(feature = "service")]
    app.add_observer(read_pass);
    app.init_resource::<Bans>()
        .init_resource::<Admins>()
        .add_message::<Kicked>()
        .add_observer(greet)
        .add_observer(say_left)
        .add_systems(PreUpdate, (answer_door, set_ready, remove_for_admins).chain().after(MessageSystems::Receive))
        .add_systems(Update, (show_out, enter))
        .add_systems(OnExit(crate::Screen::Playing), match_over);
}

/// Someone connected. The host's own player is let in as they are.
fn greet(
    link: On<Add<Connected>>,
    links: Query<(Has<HostClient>, &RemoteId), With<ClientOf>>,
    players: Query<&Player>,
    settings: Res<MultiplayerSettings>,
    time: Res<Time<Real>>,
    #[cfg(feature = "service")] own: Option<Res<crate::service::Account>>,
    mut commands: Commands,
) {
    let Ok((host, id)) = links.get(link.entity) else { return };
    if host {
        let steam_id = settings.steam_id.filter(|&id| id != 0);
        let slot = (0..).find(|slot| players.iter().all(|p| p.slot != *slot)).unwrap_or_default();
        let name = settings.player_name();
        // Only the host's own connection stays inside the program.
        let host = matches!(id.0, PeerId::Local(_));
        #[cfg(feature = "service")]
        let profile = own.as_ref().and_then(|own| own.profile().cloned());
        let player = Player {
            id: id.0,
            name,
            account: None,
            #[cfg(feature = "service")]
            profile,
            steam_id,
            slot,
            ready: false,
            host,
            admin: true,
            link: None,
        };
        let_in(&mut commands, link.entity, player);
    } else {
        commands.entity(link.entity).insert(Knocking(time.elapsed() + HELLO_WITHIN));
    }
}

fn let_in(commands: &mut Commands, link: Entity, player: Player) {
    // From here on they are sent the game's state.
    commands.entity(link).remove::<Knocking>().insert(ReplicationSender);
    commands.spawn((
        Player { link: Some(link), ..player },
        Name::new("Player"),
        Replicate::to_clients(NetworkTarget::All),
        ControlledBy { owner: link, lifetime: Lifetime::default() },
    ));
}

/// The pass is only proof if players can't write one themselves.
#[cfg(feature = "service")]
fn read_pass(
    link: On<Add<lightyear::netcode::TokenUserData>>,
    links: Query<&lightyear::netcode::TokenUserData>,
    key: Option<Res<super::PassKey>>,
    mut commands: Commands,
) {
    let (Ok(data), Some(_)) = (links.get(link.entity), key) else { return };
    let holder = crate::service::api::Holder::read(&data.0);
    let id = |id: u64| Some(id).filter(|id| *id != 0);
    let (account, steam_id) = (id(holder.account), id(holder.steam_id));
    commands.entity(link.entity).insert(Vouched { account, steam_id, name: holder.name });
}

fn answer_door(
    mut links: Query<(Entity, &RemoteId, Option<&PeerAddr>, Option<&Vouched>, &mut MessageReceiver<Hello>, &Knocking)>,
    players: Query<&Player>,
    settings: Res<MultiplayerSettings>,
    game: Res<GameInfo>,
    bans: Res<Bans>,
    admins: Res<Admins>,
    only: Option<Res<OnlyAccounts>>,
    #[cfg(feature = "service")] key: Option<Res<crate::service::PublicKey>>,
    matches: Query<&Match>,
    time: Res<Time<Real>>,
    mut commands: Commands,
) {
    // Players let in this frame aren't in the query yet.
    let mut taken: Vec<usize> = players.iter().map(|p| p.slot).collect();
    for (link, id, address, vouched, mut receiver, knocking) in &mut links {
        let Some(hello) = receiver.receive().next() else {
            if time.elapsed() > knocking.0 {
                commands.entity(link).queue_silenced(refuse(Refusal::Other("No answer from the game.".into())));
            }
            continue;
        };
        let Vouched { account, steam_id, name } = vouched.cloned().unwrap_or_default();
        let steam_id = if let PeerId::Steam(id) = id.0 { Some(id) } else { steam_id };
        // Someone who came through Steam doesn't have a pass that says it.
        let found = |(account, steam): &&(u64, Option<u64>)| {
            Some(*account) == vouched.and_then(|v| v.account) || (steam.is_some() && *steam == steam_id)
        };
        let expected = only.as_ref().and_then(|only| only.0.iter().find(found));
        let account = account.or(expected.map(|e| e.0));
        let started = matches.iter().any(|m| m.playing);
        let rules = Door {
            version: &game.online_version,
            password: &settings.password,
            banned: who(steam_id, address).is_some_and(|who| bans.0.iter().any(|ban| ban.who == who)),
            uninvited: only.is_some() && expected.is_none(),
            full: taken.len() >= settings.max_players,
            closed: started && !settings.join_mid_match,
        };
        match rules.judge(&hello) {
            Ok(()) => {
                let slot = (0..).find(|slot| !taken.contains(slot)).unwrap_or_default();
                taken.push(slot);
                let name = clean_name(if name.is_empty() { &hello.name } else { &name });
                info!("{name} joined");
                let admin = steam_id.is_some_and(|id| admins.0.contains(&id));
                let id = id.0;
                // Anyone could send a profile they got from someone else.
                #[cfg(feature = "service")]
                let profile = hello.profile.as_ref().and_then(|signed| key.as_ref()?.check(signed)).filter(|profile| {
                    account == Some(profile.account) || (steam_id.is_some() && steam_id == profile.steam_id)
                });
                let player = Player {
                    id,
                    name,
                    account,
                    #[cfg(feature = "service")]
                    profile,
                    steam_id,
                    slot,
                    ready: false,
                    host: false,
                    admin,
                    link: None,
                };
                let_in(&mut commands, link, player);
            }
            Err(why) => {
                info!("Turned someone away: {why}");
                commands.entity(link).queue_silenced(refuse(why));
            }
        }
    }
}

fn who(steam_id: Option<u64>, address: Option<&PeerAddr>) -> Option<Who> {
    match steam_id {
        Some(id) => Some(Who::Steam(id)),
        None => address.map(|a| Who::Address(a.0.ip().to_canonical())),
    }
}

fn say_left(player: On<bevy::ecs::lifecycle::Remove<Player>>, players: Query<&Player>, session: Res<Session>) {
    if session.in_charge()
        && session.online()
        && let Ok(player) = players.get(player.entity)
    {
        info!("{} left", player.name);
    }
}

fn remove_for_admins(
    mut asked: MessageReader<super::FromPlayer<Remove>>,
    players: Query<(Entity, &Player)>,
    mut commands: Commands,
) {
    for asked in asked.read() {
        let Ok((_, admin)) = players.get(asked.player) else { continue };
        let found = players.iter().find(|(_, p)| p.id == asked.message.player);
        let Some((player, _)) = found.filter(|(_, p)| admin.admin && !p.admin) else {
            warn!("{} tried to remove someone, but may not", admin.name);
            continue;
        };
        info!("{} asked for it:", admin.name);
        let ban = asked.message.ban;
        commands.queue(move |world: &mut World| kick(world, player, Refusal::Kicked(String::new()), ban));
    }
}

/// The only accounts that may join, and their Steam IDs. Without this, anyone may.
#[derive(Resource, Default)]
pub(crate) struct OnlyAccounts(pub Vec<(u64, Option<u64>)>);

/// Everyone out.
#[cfg_attr(not(feature = "dedicated-server"), expect(dead_code))]
pub(crate) fn send_away(world: &mut World, why: Refusal) {
    let players: Vec<Entity> = world.query_filtered::<Entity, With<Player>>().iter(world).collect();
    for player in players {
        kick(world, player, why.clone(), false);
    }
}

/// What decides whether someone may join.
struct Door<'a> {
    version: &'a str,
    password: &'a str,
    banned: bool,
    /// This is a ranked match, and they aren't in it.
    uninvited: bool,
    full: bool,
    closed: bool,
}

impl Door<'_> {
    fn judge(&self, hello: &Hello) -> Result<(), Refusal> {
        if self.banned {
            Err(Refusal::Banned)
        } else if self.uninvited {
            Err(Refusal::Other("This server is for ranked matches.".into()))
        } else if hello.version != self.version {
            Err(Refusal::Version(self.version.into()))
        } else if !same(self.password, &hello.password) {
            Err(Refusal::Password)
        } else if self.closed {
            Err(Refusal::Started)
        } else if self.full {
            Err(Refusal::Full)
        } else {
            Ok(())
        }
    }
}

/// Compare in the same time wherever the first difference is, so timing
/// doesn't give a password away letter by letter.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |diff, (a, b)| diff | (a ^ b)) == 0
}

/// A name that fits on one line.
pub(crate) fn clean_name(name: &str) -> String {
    let name: String = name.chars().filter(|c| !c.is_control()).take(32).collect();
    let name = name.trim();
    if name.is_empty() { "Player".into() } else { name.into() }
}

/// Say why, then close the connection once that had time to arrive.
fn refuse(why: Refusal) -> impl EntityCommand {
    move |mut link: EntityWorldMut| {
        if let Some(mut sender) = link.get_mut::<MessageSender<Goodbye>>() {
            sender.send::<Ordered>(Goodbye(why));
        }
        let now = link.world().resource::<Time<Real>>().elapsed();
        link.remove::<Knocking>().insert(Leaving(now + LEAVE_WITHIN));
    }
}

/// Close connections that had their goodbye.
fn show_out(links: Query<(Entity, &Leaving, Has<SkipNetcode>)>, time: Res<Time<Real>>, mut commands: Commands) {
    for (link, leaving, steam) in &links {
        if time.elapsed() < leaving.0 {
            continue;
        }
        commands.entity(link).remove::<Leaving>();
        if steam {
            // Steam's connection is the link itself.
            commands.trigger(Unlink { entity: link, reason: UnlinkReason::UserRequested(None) });
        } else {
            commands.entity(link).insert(Disconnecting);
        }
    }
}

/// Put a player out, on the copy in charge.
pub(super) fn kick(world: &mut World, player: Entity, reason: Refusal, ban: bool) {
    let Some(found) = world.get::<Player>(player).cloned() else { return };
    if !world.resource::<Session>().in_charge() {
        super::MessageCommands::send_to_server(&mut world.commands(), Remove { player: found.id, ban });
        world.flush();
        return;
    }
    let Some(link) = found.link.filter(|&l| world.get::<HostClient>(l).is_none()) else { return };
    info!("Removed {}: {reason}", found.name);
    if ban && let Some(who) = who(found.steam_id, world.get::<PeerAddr>(link)) {
        world.resource_mut::<Bans>().0.push(Ban { who, about: found.name.replace('#', "") });
    }
    world.write_message(Kicked { player: found, reason: reason.clone() });
    // They stop playing now; the connection lasts until they know why.
    let mut owned = world.query::<(Entity, &ControlledBy)>();
    let owned: Vec<Entity> = owned.iter(world).filter(|(_, by)| by.owner == link).map(|(e, _)| e).collect();
    for entity in owned {
        world.commands().entity(entity).try_despawn();
    }
    world.flush();
    if let Ok(mut link) = world.get_entity_mut(link) {
        link.remove::<ReplicationSender>();
        refuse(reason).apply(link);
    }
}

fn set_ready(mut said: MessageReader<super::FromPlayer<Ready>>, mut players: Query<&mut Player>) {
    // Only the last word of each counts.
    let last: HashMap<Entity, bool> = said.read().map(|m| (m.player, m.message.0)).collect();
    for (player, ready) in last {
        if let Ok(mut player) = players.get_mut(player) {
            player.ready = ready;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_door_gives_the_most_useful_reason() {
        let door = Door { version: "1.2", password: "", banned: false, uninvited: false, full: false, closed: false };
        let hello =
            |version: &str, password: &str| Hello { version: version.into(), password: password.into(), ..default() };
        assert_eq!(door.judge(&hello("1.2", "")), Ok(()));
        assert_eq!(door.judge(&hello("1.1", "")), Err(Refusal::Version("1.2".into())));
        let door = Door { password: "sesame", uninvited: false, full: true, ..door };
        assert_eq!(door.judge(&hello("1.2", "Sesame")), Err(Refusal::Password));
        assert_eq!(door.judge(&hello("1.2", "sesame")), Err(Refusal::Full));
        assert_eq!(Door { banned: true, ..door }.judge(&hello("1.1", "")), Err(Refusal::Banned));
    }

    #[test]
    fn names_fit_on_one_line() {
        assert_eq!(clean_name("  Ada\n\u{7}  "), "Ada");
        assert_eq!(clean_name("\n"), "Player");
        assert_eq!(clean_name(&"é".repeat(90)).chars().count(), 32);
    }
}
