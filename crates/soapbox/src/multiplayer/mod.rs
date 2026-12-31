//! Playing together: hosting, joining, players, shared state and messages.
//!
//! One copy of the game is in charge, and the others send it their input.
//! Which copy that is depends on how the match was started, but the game's
//! rules are written once:
//!
//! | [`Session`] | In charge | Others |
//! | --- | --- | --- |
//! | `Local` | This copy, alone. What "Play" starts | none |
//! | `Hosting` | This copy, whose player also plays | join it |
//! | `Dedicated` | A program with no window | join it |
//! | `Joined` | Someone else's copy | |
//!
//! Everyone who is there is an entity with [`Player`]. When the match starts, a
//! game gives each of them something to move:
//!
//! ```no_run
//! # use soapbox::prelude::*;
//! # use serde::{Deserialize, Serialize};
//! #[derive(Component, Serialize, Deserialize, Clone, PartialEq, Debug)]
//! struct Ship;
//! #[derive(Component, Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
//! struct Place(Vec2);
//! #[derive(Serialize, Deserialize, Reflect, Clone, PartialEq, Debug, Default, MapEntities)]
//! struct Steer(Vec2);
//!
//! fn rules(app: &mut App) {
//!     // What is sent, which has to be the same in every copy of the game.
//!     replicate!(app; Ship, Place => predict());
//!     app.add_player_input::<Steer>();
//!     app.add_observer(give_ship).add_systems(FixedUpdate, fly);
//! }
//!
//! // Only happens on the copy in charge, which sends the ship to the others.
//! fn give_ship(enters: On<PlayerEnters>, mut commands: Commands) {
//!     commands.spawn_for_player(&enters.player, (Ship, Place::default()));
//! }
//!
//! // Runs where the rules run, and early for your own ship.
//! fn fly(mut ships: Query<(&mut Place, &ActionState<Steer>), Simulated>) {
//!     for (mut place, input) in &mut ships {
//!         place.0 += input.0.0.clamp_length_max(1.0) * 4.0;
//!     }
//! }
//! ```
//!
//! Put `.run_if(in_charge)` on rules that only the copy in charge should run,
//! such as damage and scores. With `app.linear_interpolate::<Place>()`, for
//! which `Place` needs Bevy's `Ease`, what others move glides between two
//! updates instead of jumping. This is built on [lightyear], and everything it
//! can do is still available.

mod listing;
#[cfg(feature = "client")]
mod menus;
mod messages;
#[cfg(feature = "server-list")]
mod official;
mod players;
mod session;
#[cfg(feature = "steam")]
pub(crate) mod steam;
mod transport;
#[cfg(feature = "voice-chat")]
mod voice;

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use bevy::ecs::error::{BevyError, ErrorContext};
use bevy::ecs::system::ScheduleSystem;
use bevy::prelude::*;

/// The networking library this is built on.
pub use lightyear;
use lightyear::prelude::client::{ClientPlugins, InputDelayConfig, InputTimelineConfig};
use lightyear::prelude::input::client::InputSystems;
use lightyear::prelude::input::native::{ActionState, InputMarker, InputPlugin};
use lightyear::prelude::server::ServerPlugins;
use lightyear::prelude::*;

pub use listing::{FindMatches, Listing, Listings, RunBy};
#[cfg(feature = "client")]
pub use menus::{AppLobbyExt, OnlineSettings};
pub use messages::{AppMessageExt, FromPlayer, FromServer, MessageCommands, To};
#[cfg(feature = "playtest")]
pub(crate) use players::Entered;
#[cfg(all(feature = "dedicated-server", feature = "service"))]
pub(crate) use players::OnlyAccounts;
#[cfg(feature = "dedicated-server")]
pub(crate) use players::send_away;
pub use players::{Admins, Ban, Bans, Kicked, OwnedEntities, Player, PlayerEnters, Refusal, Who, find_owned};
#[cfg(feature = "dedicated-server")]
pub(crate) use session::host_dedicated;
pub use session::{
    Host, HostOn, Join, JoinTo, LeftMatch, Match, MultiplayerSettings, Session, SessionCommands, in_charge, online,
};
#[cfg(feature = "steam")]
pub use steam::InviteCommands;
pub use transport::BadNetwork;
#[cfg(all(feature = "service", feature = "dedicated-server"))]
pub(crate) use transport::random_key;
#[cfg(all(feature = "voice-chat", feature = "audio", feature = "3d"))]
pub use voice::VoiceFrom;
#[cfg(all(feature = "voice-chat", feature = "audio"))]
pub(crate) use voice::play_voices;
#[cfg(feature = "voice-chat")]
pub use voice::{Speaking, TalkWith, Voice, VoiceGroup, VoiceSettings, sync_team_voice};
#[cfg(feature = "service-host")]
pub(crate) use {players::clean_name, transport::protocol_id};
#[cfg(all(feature = "web", feature = "dedicated-server"))]
pub(crate) use {session::reopen_dedicated, transport::WebIdentity};
#[cfg(feature = "service")]
pub(crate) use {
    session::{join_ranked, join_with_pass},
    transport::PassKey,
};

/// How the game was set up, from [`Game`](crate::Game).
#[derive(Clone, Debug)]
pub(crate) struct MultiplayerPlugin {
    pub max_players: usize,
    pub start_when_full: bool,
    pub ticks_per_second: f64,
    pub dedicated: bool,
    /// Where the list of official servers is.
    #[cfg(feature = "server-list")]
    pub official: Option<String>,
    #[cfg(feature = "service")]
    pub service: Option<crate::service::Service>,
    #[cfg(feature = "service")]
    pub service_key: Option<crate::service::PublicKey>,
    #[cfg(feature = "service")]
    pub unlocks: crate::service::Unlocks,
    /// Whether there is a window with menus to add to.
    #[cfg_attr(not(feature = "client"), allow(dead_code))]
    pub menus: bool,
}

impl Plugin for MultiplayerPlugin {
    fn build(&self, app: &mut App) {
        let tick_duration = Duration::from_secs_f64(1.0 / self.ticks_per_second);
        // Any copy can host or join later, so both halves are always there.
        app.add_plugins((ClientPlugins { tick_duration }, ServerPlugins { tick_duration }));
        app.insert_resource(PredictionManager::default())
            // Your own input counts at once. The default waits a few frames for the network.
            .insert_resource(InputTimelineConfig::default().with_input_delay(InputDelayConfig::no_input_delay()))
            // Show others far enough in the past that there is nearly always a newer place to move them
            // to. Lightyear's default, 5 ms, is less than the time between two updates.
            .insert_resource(InterpolationConfig::default().with_min_delay(tick_duration * 3))
            .insert_resource(MultiplayerSettings {
                max_players: self.max_players,
                start_when_full: self.start_when_full,
                ..default()
            })
            .set_error_handler(handle_error)
            .add_plugins((messages::plugin, players::plugin, session::plugin { dedicated: self.dedicated }))
            .add_plugins((listing::plugin, crate::cues::plugin));
        #[cfg(feature = "voice-chat")]
        app.add_plugins(voice::plugin);
        #[cfg(feature = "server-list")]
        if let Some(url) = self.official.clone() {
            app.insert_resource(official::Official::new(url)).add_plugins(official::plugin);
        }
        #[cfg(feature = "service")]
        {
            app.insert_resource(self.unlocks.clone());
            if let Some(key) = self.service_key.clone() {
                app.insert_resource(key);
            }
            if let Some(service) = self.service.clone() {
                app.insert_resource(service).add_plugins(crate::service::plugin);
            }
        }
        #[cfg(feature = "client")]
        if self.menus {
            app.add_plugins(menus::plugin);
            // Ticks are further apart than frames, so what moves every tick is shown in between.
            app.add_observer(|new: On<Add<Predicted>>, mut commands: Commands| {
                commands.entity(new.entity).insert(FrameInterpolate);
            });
            app.add_observer(|new: On<Add<ControlledBy>>, mut commands: Commands| {
                commands.entity(new.entity).insert(FrameInterpolate);
            });
        }
        #[cfg(feature = "steam")]
        app.add_plugins(steam::plugin);
    }
}

/// What this copy of the game works out by itself: everything where the rules
/// run, and the player's own things while playing in someone else's match.
/// Use it as the filter of queries in systems that move things.
pub type Simulated = Or<(With<Predicted>, With<Replicate>)>;

/// Register replicated components on an app in the order given.
///
/// Use the same list on every copy, including the server. Each type gets
/// `app.component::<T>().replicate()`. After `=>`, chain Lightyear methods
/// just as you would on that registration.
///
/// ```
/// use soapbox::prelude::*;
/// use serde::{Deserialize, Serialize};
///
/// #[derive(Component, Serialize, Deserialize, Clone, PartialEq, Debug)]
/// struct Health(u8);
/// #[derive(Component, Serialize, Deserialize, Clone, PartialEq, Debug)]
/// struct Aim(f32);
///
/// fn rules(app: &mut App) {
///     replicate!(app;
///         Health,
///         Aim => predict().with_rollback_condition(|a, b| (a.0 - b.0).abs() > 0.01),
///     );
/// }
/// ```
#[macro_export]
macro_rules! replicate {
    ($app:ident; $($ty:ty $(=> $($method:ident($($args:tt)*)).+)?),+ $(,)?) => {{
        use $crate::multiplayer::lightyear::prelude::{AppComponentExt as _, PredictionBuilderExt as _};
        $(
            $app.component::<$ty>().replicate()$($(.$method($($args)*))+)?;
        )+
    }};
}

/// What a game adds for multiplayer.
pub trait AppMultiplayerExt {
    /// Send this kind of input from each player to the copy in charge.
    ///
    /// Everything a player [owns](Player::owns) gets an [`ActionState`] with
    /// their input. On the player's own copy it also has an [`InputMarker`]:
    /// write the input there with [`add_input_systems`](Self::add_input_systems).
    fn add_player_input<I: PlayerInput>(&mut self) -> &mut Self;

    /// Write local input in [`WriteInput`] of `FixedPreUpdate`, before it is sent.
    /// Register the input type on every copy, but add these systems only on
    /// copies that supply input. Run conditions and chains work as in [`App::add_systems`].
    fn add_input_systems<M>(&mut self, systems: impl IntoScheduleConfigs<ScheduleSystem, M>) -> &mut Self;
}

/// Where systems write the player's input, in `FixedPreUpdate`.
pub use InputSystems::WriteClientInputs as WriteInput;

/// What a type needs to be sent as input. Derive [`MapEntities`](derive@bevy::ecs::entity::MapEntities)
/// and mark any fields that hold entity references with `#[entities]`.
pub trait PlayerInput:
    serde::Serialize
    + serde::de::DeserializeOwned
    + Clone
    + PartialEq
    + Default
    + std::fmt::Debug
    + Reflect
    + FromReflect
    + bevy::reflect::TypePath
    + bevy::reflect::GetTypeRegistration
    + bevy::reflect::Typed
    + bevy::ecs::entity::MapEntities
    + Send
    + Sync
    + 'static
{
}

impl<T> PlayerInput for T where
    T: serde::Serialize
        + serde::de::DeserializeOwned
        + Clone
        + PartialEq
        + Default
        + std::fmt::Debug
        + Reflect
        + FromReflect
        + bevy::reflect::TypePath
        + bevy::reflect::GetTypeRegistration
        + bevy::reflect::Typed
        + bevy::ecs::entity::MapEntities
        + Send
        + Sync
        + 'static
{
}

impl AppMultiplayerExt for App {
    fn add_input_systems<M>(&mut self, systems: impl IntoScheduleConfigs<ScheduleSystem, M>) -> &mut Self {
        self.add_systems(FixedPreUpdate, systems.in_set(WriteInput))
    }

    fn add_player_input<I: PlayerInput>(&mut self) -> &mut Self {
        // The copy in charge needs to know how far behind each player sees the others, to judge their shots.
        let config = input::InputConfig::<I> { lag_compensation: true, ..default() };
        self.add_plugins(InputPlugin::<I> { config })
            // What a player owns gets its input here, whichever of the two arrives first.
            .add_observer(|owned: On<Add<ControlledBy>>, players: Query<(), With<Player>>, mut commands: Commands| {
                if !players.contains(owned.entity) {
                    commands.entity(owned.entity).insert_if_new(ActionState::<I>::default());
                }
            })
            .add_observer(|mine: On<Add<Controlled>>, players: Query<(), With<Player>>, mut commands: Commands| {
                if !players.contains(mine.entity) {
                    commands.entity(mine.entity).insert(InputMarker::<I>::default());
                }
            })
    }
}

/// Set when the host turned out to send different things than this copy
/// expects. An error handler can only reach statics.
static DIFFERENT_PROTOCOL: AtomicBool = AtomicBool::new(false);

/// Bevy stops the program on any error in a system or command. Online, that
/// would let one odd packet end the game, so shipping builds only log it.
fn handle_error(error: BevyError, context: ErrorContext) {
    // Lightyear doesn't export the error's type.
    if error.to_string().contains("protocol doesn't match") {
        DIFFERENT_PROTOCOL.store(true, Ordering::Relaxed);
        warn!("The host runs a different version of the game: {error}");
    } else if cfg!(debug_assertions) {
        bevy::ecs::error::panic(error, context);
    } else {
        bevy::ecs::error::error(error, context);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn input_systems_run_in_order_before_input_is_sent() {
        #[derive(Resource, Default)]
        struct Input(String);

        let mut app = App::new();
        app.init_resource::<Input>()
            .add_systems(FixedPreUpdate, (|mut input: ResMut<Input>| input.0.push('a')).before(WriteInput))
            .add_input_systems(
                (|mut input: ResMut<Input>| input.0.push('b'), |mut input: ResMut<Input>| input.0.push('c'))
                    .chain()
                    .run_if(resource_exists::<Input>),
            )
            .add_systems(FixedPreUpdate, (|mut input: ResMut<Input>| input.0.push('d')).after(WriteInput));
        app.world_mut().run_schedule(FixedPreUpdate);
        assert_eq!(app.world().resource::<Input>().0, "abcd");
    }
}
