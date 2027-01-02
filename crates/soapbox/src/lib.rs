//! Gameplay, menus, saved settings, graphics, audio and multiplayer for [Bevy](bevy) games.
//! With the default features, spawn a 3D camera at startup so the menu can draw.
//!
//! ```no_run
//! # #[cfg(feature = "3d")] {
//! use soapbox::prelude::*;
//!
//! Game::new("my_game", "My Game", env!("CARGO_PKG_VERSION"))
//!     .build()
//!     .add_systems(Startup, |mut commands: Commands| {
//!         commands.spawn((Camera3d::default(), MainCamera));
//!     })
//!     .add_systems(OnEnter(Screen::Playing), || info!("Go!"))
//!     .run();
//! # }
//! ```
//!
//! [`Game`] returns a normal Bevy [`App`](bevy::prelude::App), so everything
//! Bevy can do still works. The game's own `Cargo.toml` also has to list `bevy`,
//! because Bevy's derives look for it there. Use
//! [soapbox-build](https://docs.rs/soapbox-build/0.4.0/soapbox_build/) to ship the bundled font
//! license or Steam runtime alongside the game.
//!
//! [The Soapbox Book](https://mcaveniathor.github.io/soapbox/) walks through
//! a small multiplayer game, from the first menu to testing its rules.
//! See the [README](https://github.com/mcaveniathor/soapbox/tree/v0.4.0#readme)
//! for a quick start and the [server guide](https://mcaveniathor.github.io/soapbox/servers.html)
//! for hosting matches.
//!
//! Debug builds of a game from the starter keep only line numbers for
//! backtraces, because full debug information takes gigabytes of memory and
//! disk. For a debugger, build with `CARGO_PROFILE_DEV_DEBUG=full`, or write
//! `debug = true` under `[profile.dev]` in the game's `Cargo.toml`. The
//! [README](https://github.com/mcaveniathor/soapbox/tree/v0.4.0#debug-information) says how
//! to get it for dependencies too.
//!
//! ## Common tasks
//!
//! - Declare saved options with [`settings!`] (`client`) and rebindable actions
//!   with [`buttons!`] (`controls`). Register settings before [`Game::build`].
//! - Register shared components in the same order with [`replicate!`] (`multiplayer`).
//! - Use [`items::Items`] for distinct objects and [`resources::Stockpile`] for
//!   quantities. Put `Item` and `Stockpile` on a container to carry its contents.
//! - Implement [`gameplay`] traits for movement, targeting, combat, timers, scores and victory conditions.
//! - Exercise rules without a window using [`playtest::Playtest`] (`playtest`).
//!
//! ## Features
//!
//! | Feature | Adds |
//! | --- | --- |
//! | (none) | [`Game::build_dedicated`], [`Screen`], [`rng`], [`mod@cues`], [`gameplay`]: runs with no window |
//! | `client` (default) | A window, saved settings, menus, pause and gamepad support ([`client`]) |
//! | `controls` | Keys that players can change, and prompts that show them ([`client::Control`]) |
//! | `graphics` (default) | Quality and effects settings, presets, FPS counter ([`graphics`]) |
//! | `3d` (default) | Bevy's 3D renderer, and what [`scene`] has for it |
//! | `ray-tracing` | Ray-traced lighting as a setting, for graphics cards that can |
//! | `upscaling` | FSR 3.1 as a setting: faster at high resolutions, on graphics cards of every make |
//! | `2d` | Bevy's 2D renderer, and a camera that follows and fits the window ([`scene::Camera2dRig`]) |
//! | `audio` (default) | Volume settings, loops that fade between screens, menu sounds ([`audio`]) |
//! | `feel` | Shake, rumble, flashes, particles and sounds for cues, and settings for them ([`feel`]) |
//! | `steam` | Steam, its overlay and controller pictures ([`steam`]) |
//! | `multiplayer` | Hosting, joining, players, shared state, prediction, a lobby ([`multiplayer`]) |
//! | `save-games` | Save, autosave and load versioned checkpoints ([`save_games`]) |
//! | `abilities` | Limited uses, cooldowns and temporary effects ([`abilities`]) |
//! | `combat` | Health, aim time and magazine reloads ([`combat`]) |
//! | `generation` | Seeded rooms, walls and doorway clearance ([`generation`]) |
//! | `perception` | Sight lines, cover, hearing and detection ([`perception`]) |
//! | `patrol` | Repeating routes with stops and investigations ([`patrol`]) |
//! | `navigation` | Shortest paths, next steps and nearest reachable targets ([`navigation`]) |
//! | `interactions` | Choose a nearby action and explain blocked ones ([`interactions`]) |
//! | `inventory` | Slotted storage, stacks and transfers ([`inventory`]) |
//! | `inventory-ui` | Interactive inventory views ([`inventory_ui`]) |
//! | `items` | Things that people pick up, carry, hand over and put down ([`mod@items`]) |
//! | `resources` | Store, transfer, convert and trade supplies ([`resources`]) |
//! | `direct-connect` | Join by address, without Steam |
//! | `voice-chat` | Players talk to each other. Talking needs `steam`, hearing needs `audio` ([`multiplayer::Voice`]) |
//! | `physics-2d`, `physics-3d` | Avian physics that also works online, fair shots and projectiles ([`physics`]) |
//! | `dedicated-server` | A server program with settings, admins, bans and a log ([`server`]) |
//! | `server-list` | Marks your own servers in the list, from a file you host ([`Game::official_servers`]) |
//! | `service` | Finds servers, ranks, unlocks and ranked matches through your own service ([`service`]) |
//! | `service-host` | That service, as a mode of the server program |
//! | `browser` | WebGL2 rendering for static browser games |
//! | `web` | Browser builds that play online, and servers for them |
//! | `default-font` (default) | Fira Sans for all text that doesn't pick a font |
//! | `dev-tools` | Scripted input and screenshots ([`dev_tools`]) |
//! | `playtest` | Tests that play the game without a window ([`playtest`]) |

#[cfg(feature = "abilities")]
pub mod abilities;
#[cfg(feature = "3d")]
pub mod areas;
#[cfg(feature = "audio")]
pub mod audio;
#[cfg(feature = "client")]
pub mod client;
#[cfg(feature = "combat")]
pub mod combat;
pub mod cues;
#[cfg(feature = "dev-tools")]
pub mod dev_tools;
#[cfg(feature = "feel")]
pub mod feel;
mod game;
pub mod gameplay;
#[cfg(feature = "generation")]
pub mod generation;
#[cfg(feature = "graphics")]
pub mod graphics;
#[cfg(feature = "interactions")]
pub mod interactions;
#[cfg(feature = "inventory")]
pub mod inventory;
#[cfg(feature = "inventory-ui")]
pub mod inventory_ui;
#[cfg(feature = "items")]
pub mod items;
#[cfg(feature = "multiplayer")]
pub mod multiplayer;
#[cfg(feature = "navigation")]
pub mod navigation;
#[cfg(feature = "patrol")]
pub mod patrol;
#[cfg(feature = "perception")]
pub mod perception;
#[cfg(any(feature = "physics-2d", feature = "physics-3d"))]
pub mod physics;
#[cfg(feature = "playtest")]
pub mod playtest;
#[cfg(feature = "resources")]
pub mod resources;
pub mod rng;
#[cfg(feature = "save-games")]
pub mod save_games;
#[cfg(any(feature = "2d", feature = "3d"))]
pub mod scene;
mod screen;
#[cfg(feature = "dedicated-server")]
pub mod server;
#[cfg(feature = "service")]
pub mod service;
#[cfg(feature = "steam")]
pub mod steam;
#[cfg(feature = "audio")]
pub mod synth;

pub use game::{Game, GameInfo};
pub use screen::{PlayCommands, Screen};

/// Everything a game usually needs, including Bevy's own prelude.
pub mod prelude {
    #[cfg(feature = "abilities")]
    pub use crate::abilities::{AbilityCharges, TimedEffect};
    #[cfg(feature = "controls")]
    pub use crate::buttons;
    #[cfg(feature = "combat")]
    pub use crate::combat::{AimLock, HitPoints, Magazine};
    pub use crate::cues::{AppCueExt, Cue, CueCommands};
    pub use crate::gameplay::{
        AllObjectivesComplete, Calendar, CapturePoint, Channel, DamageOutcome, Damageable, Decision, Encounter,
        Equipment, Equippable, Experience, Exposure, Extraction, FirstToScore, HasCharges, HasCooldown, HasHealth,
        HasLifetime, HasProgress, LootEntry, LootTable, Modifier, MovementInput, MovingTarget, Need, Objective,
        PickupMode, PickupRule, PlayerOwned, ProductionQueue, Quest, Regenerating, Relation, Reputation, Requirement,
        RoundPhase, RoundRules, Scored, SpawnPoint, Stacking, StatModifier, StatusEffect, SteeringAgent, Targetable,
        TeamMember, Threat, TimedAction, TriggerZone, WinCondition, WorkOrder, ZoneEvent, ZoneOccupants,
        action_progress, active_objectives, advance_round, all_of, any_of, apply_effect, arrive, can_damage,
        can_pick_up, cancel_action, contribute, damage, despawn_expired, evade, first_failure, flee,
        intercept_direction, intercept_time, last_team_standing, lowest_health_ally, modified_stat, nearest_enemy,
        nearest_spawn, nearest_target, nearest_visible, objective_progress, orbit, periodic, pickup_winner,
        predicted_position, pursue, random_spawn, regenerate, roll_loot, safest_spawn, scoreboard, seek, standings,
        start_action, steer_towards, targets_in_range, team_score, team_spawn, tick_action, tick_cooldowns,
        tick_cooldowns_filtered, tick_effects, tick_lifetimes, unmet_requirements, winning_player,
    };
    #[cfg(feature = "generation")]
    pub use crate::generation::{RoomGrid, RoomLayout};
    #[cfg(feature = "navigation")]
    pub use crate::navigation::{Routes, routes_from};
    #[cfg(feature = "patrol")]
    pub use crate::patrol::{Patrol, PatrolMode};
    #[cfg(feature = "perception")]
    pub use crate::perception::{Awareness, LineOfSight, Noise, VisionCone, loudest_noise};
    #[cfg(feature = "multiplayer")]
    pub use crate::replicate;
    #[cfg(feature = "resources")]
    pub use crate::resources::{
        CraftError, CraftingStation, ExchangeError, Recipe, StaticRecipe, StaticTradeOffer, StockError, Stockpile,
        TradeOffer, TradeShortages,
    };
    pub use crate::rng::{Rng, Seed};
    #[cfg(feature = "client")]
    pub use crate::settings;
    pub use crate::{Game, GameInfo, PlayCommands, Screen};
    pub use crate::{charges, cooldown, cues, lifetime, loot_table, movement_input, player_owned};
    #[cfg(feature = "resources")]
    pub use crate::{recipes, trades};
    #[doc(no_inline)]
    pub use bevy::prelude::*;

    #[cfg(feature = "3d")]
    pub use crate::areas::{Area, Areas, Heard, Opening};
    #[cfg(feature = "audio")]
    pub use crate::audio::{
        AudioSample, AudioSettings, Bus, Loop, Mix, OnComplete, PlaybackSettings, SamplePlayer, samples, sound,
    };
    #[cfg(all(feature = "audio", feature = "3d"))]
    pub use crate::audio::{Ears, Emitter, Hum};
    #[cfg(feature = "client")]
    pub use crate::client::{
        AppClientExt, Line, LivePage, MenuCommands, MenuItem, PauseMode, Row, Tab, Theme, Ui, UiSound, menu_closed,
        paused,
    };
    #[cfg(feature = "controls")]
    pub use crate::client::{Control, Controls};
    #[cfg(all(feature = "feel", any(feature = "2d", feature = "3d")))]
    pub use crate::feel::Burst;
    #[cfg(feature = "feel")]
    pub use crate::feel::{Feel, FeelSettings};
    #[cfg(feature = "graphics")]
    pub use crate::graphics::GraphicsSettings;
    #[cfg(all(feature = "interactions", feature = "controls"))]
    pub use crate::interactions::InteractionHint;
    #[cfg(feature = "interactions")]
    pub use crate::interactions::{Interactable, InteractionChoice, Interactions, Interactor, within_reach};
    #[cfg(feature = "inventory")]
    pub use crate::inventory::{
        Durable, Inventory, InventoryError, InventoryFilter, ItemSpec, ItemStack, LootContainer, Offer, OrderIssue,
        SortableItem, Stackable, Valuable, Weighable,
    };
    #[cfg(feature = "inventory-ui")]
    pub use crate::inventory_ui::{
        InventoryFocus, InventoryLabel, InventoryLayout, InventoryRequest, InventorySlot, InventoryView,
    };
    #[cfg(feature = "inventory")]
    pub use crate::items;
    #[cfg(feature = "items")]
    pub use crate::items::{Carrier, HANDS, Held, Item, Items};
    #[cfg(all(feature = "multiplayer", feature = "client"))]
    pub use crate::multiplayer::AppLobbyExt;
    #[cfg(feature = "multiplayer")]
    pub use crate::multiplayer::lightyear::prelude::{
        AppComponentExt as _, AppInterpolationExt as _, Controlled, Interpolated, InterpolationRegistrationExt as _,
        InterpolationTarget, NetworkTarget, Predicted, PredictionBuilderExt as _, Replicate,
        input::native::{ActionState, InputMarker},
    };
    #[cfg(feature = "multiplayer")]
    pub use crate::multiplayer::{
        AppMessageExt, AppMultiplayerExt, FromPlayer, FromServer, HostOn, JoinTo, MessageCommands, OwnedEntities,
        Player, PlayerEnters, Session, SessionCommands, Simulated, To, WriteInput, find_owned, in_charge,
    };
    #[cfg(feature = "voice-chat")]
    pub use crate::multiplayer::{Speaking, Voice, VoiceGroup, sync_team_voice};
    #[cfg(all(feature = "physics-2d", not(feature = "physics-3d"), feature = "multiplayer"))]
    pub use crate::physics::d2::AppPhysicsExt;
    #[cfg(all(feature = "physics-2d", not(feature = "physics-3d")))]
    pub use crate::physics::d2::{
        FlyingProjectile, Hit, Projectile, ProjectileEnd, ProjectileHit, Projectiles, Shootable, Shots,
        avian::prelude::*,
    };
    #[cfg(all(feature = "physics-3d", not(feature = "physics-2d"), feature = "multiplayer"))]
    pub use crate::physics::d3::AppPhysicsExt;
    #[cfg(all(feature = "physics-3d", not(feature = "physics-2d")))]
    pub use crate::physics::d3::{
        FlyingProjectile, Hit, Projectile, ProjectileEnd, ProjectileHit, Projectiles, Shootable, Shots,
        avian::prelude::*,
    };
    #[cfg(feature = "save-games")]
    pub use crate::save_games::{
        AppAutosaveExt, AutosaveFailed, AutosaveRequested, AutosaveSettings, AutosaveTrigger, SaveError, SaveGame,
        SaveGames,
    };
    #[cfg(any(feature = "2d", feature = "3d"))]
    pub use crate::scene::*;
    #[cfg(feature = "service")]
    pub use crate::service::{
        Account, AccountCommands, Profile, RankedCommands, RankedMatch, RankedResult, RankedStarts, Unlock,
    };
    #[cfg(feature = "steam")]
    pub use crate::steam::Steam;
    #[cfg(feature = "multiplayer")]
    pub use bevy::ecs::entity::MapEntities;
    #[cfg(feature = "client")]
    #[doc(no_inline)]
    pub use bevy::settings::{ReflectSettingsGroup, SettingsGroup};
    #[cfg(feature = "3d")]
    pub use bevy::shape::Aabb3d;
}
