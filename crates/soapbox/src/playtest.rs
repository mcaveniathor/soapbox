//! Tests that play the game: without a window, tick by tick, as fast as the
//! computer can. Only with the `playtest` feature.
//!
//! ```
//! use soapbox::playtest::Playtest;
//! use soapbox::prelude::*;
//!
//! #[derive(Component)]
//! struct Ball(f32);
//!
//! fn rules(app: &mut App) {
//!     app.add_systems(OnEnter(Screen::Playing), |mut commands: Commands| {
//!         commands.spawn(Ball(10.0));
//!     });
//!     app.add_systems(FixedUpdate, |time: Res<Time>, mut balls: Query<&mut Ball>| {
//!         for mut ball in &mut balls {
//!             ball.0 -= 2.0 * time.delta_secs();
//!         }
//!     });
//! }
//!
//! // In a file in `tests/`, this is the inside of a `#[test]`.
//! let mut play = Playtest::new(Game::new("my_game", "My Game", "1.0"), rules);
//! play.start();
//! play.ticks(64);
//! assert!(play.one::<Ball>().0 < 9.0);
//! play.until("the ball lands", 10.0, |world| world.query::<&Ball>().iter(world).all(|ball| ball.0 <= 0.0));
//! ```
//!
//! The same test does the same every time on the same computer. On another
//! one, physics can come out a little different, so leave some room: check
//! that something moved further than 3 metres, not that it moved 3.2.
//!
//! There are no menus and no keys here. In a game with multiplayer,
//! `Playtest::input` is what the player wants to do, in the form that the
//! rules get it. With `direct-connect`, `Playtest::online` plays with several
//! copies of the game at once.

use std::any::type_name;

use bevy::app::PluginsState;
use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;

use crate::rng::Seed;
use crate::{Game, Screen};

#[cfg(feature = "direct-connect")]
mod online;
#[cfg(feature = "direct-connect")]
pub use online::OnlinePlaytest;

/// Updates without a tick after which the game must be standing still.
const STUCK: u32 = 1000;
/// How long a match may take to begin, in seconds of play.
const START_WITHIN: f32 = 10.0;

/// A game that a test plays, alone and without a window.
pub struct Playtest {
    app: App,
    /// Whether others play along, for whom time has to pass too.
    #[cfg(feature = "direct-connect")]
    online: bool,
    /// Whether it wrote `AppExit`, after which nothing in it runs any more.
    #[cfg(feature = "direct-connect")]
    quit: bool,
}

/// How many ticks there were.
#[derive(Resource, Default)]
struct Ticks(u64);

impl Playtest {
    /// Build this game with these rules, which are what its `main` adds to the
    /// `App` other than looks and controls. It waits at [`Screen::Menu`];
    /// change what the test needs with [`world_mut`](Self::world_mut), then
    /// [`start`](Self::start).
    ///
    /// [`Seed`] is 1. Insert another to play a different game.
    pub fn new(game: Game, rules: impl FnOnce(&mut App)) -> Self {
        let mut app = game.build_playtest();
        app.insert_resource(TimeUpdateStrategy::FixedTimesteps(1))
            .insert_resource(Seed(1))
            .init_resource::<Ticks>()
            .add_systems(FixedLast, |mut ticks: ResMut<Ticks>| ticks.0 += 1);
        rules(&mut app);
        while app.plugins_state() == PluginsState::Adding {
            bevy::tasks::tick_global_task_pools_on_main_thread();
        }
        app.finish();
        app.cleanup();
        Self {
            app,
            #[cfg(feature = "direct-connect")]
            online: false,
            #[cfg(feature = "direct-connect")]
            quit: false,
        }
    }

    /// Go from the menu to [`Screen::Playing`]. In a game with multiplayer,
    /// the player has then had their `PlayerEnters`.
    #[track_caller]
    pub fn start(&mut self) {
        self.world_mut().resource_mut::<NextState<Screen>>().set(Screen::Playing);
        self.until("the match begins", START_WITHIN, |world| {
            #[cfg(feature = "multiplayer")]
            if world.query_filtered::<(), With<crate::multiplayer::Entered>>().iter(world).next().is_none() {
                return false;
            }
            *world.resource::<State<Screen>>().get() == Screen::Playing
        });
    }

    /// Run this many ticks, which is how often `FixedUpdate` runs. There are
    /// 64 in a second, unless [`Game::tick_rate`] says otherwise.
    ///
    /// # Panics
    ///
    /// If the game's time stands still.
    #[track_caller]
    pub fn ticks(&mut self, ticks: u32) {
        let end = self.tick() + u64::from(ticks);
        while self.tick() < end {
            self.step();
        }
    }

    /// Run until something is true. `what` is for the message if it never is.
    ///
    /// # Panics
    ///
    /// If it isn't true after this many seconds of the game's time, or if that
    /// stands still.
    #[track_caller]
    pub fn until(&mut self, what: &str, seconds: f32, mut done: impl FnMut(&mut World) -> bool) {
        let start = self.tick();
        let ticks = (seconds / self.world().resource::<Time<Fixed>>().timestep().as_secs_f32()).ceil() as u64;
        while !done(self.world_mut()) {
            let tick = self.tick();
            assert!(tick - start < ticks, "waited {seconds} seconds until {what}, and gave up at tick {tick}");
            self.step();
        }
    }

    /// Update until there was a tick. That is one update, unless the game
    /// slowed its time down.
    #[track_caller]
    fn step(&mut self) {
        #[cfg(feature = "direct-connect")]
        assert!(!self.online, "this copy plays with others; let time pass with `OnlinePlaytest`'s `run` or `until`");
        let before = self.tick();
        for _ in 0..STUCK {
            self.app.update();
            if self.tick() > before {
                return;
            }
        }
        panic!("the game's time stands still at tick {before}; is it paused?");
    }

    /// How many ticks there were since the game was built.
    pub fn tick(&self) -> u64 {
        self.world().resource::<Ticks>().0
    }

    /// What the player does from now on, until this is called again. The type
    /// is one that the rules gave to `add_player_input`.
    ///
    /// # Panics
    ///
    /// If they didn't.
    #[cfg(feature = "multiplayer")]
    #[track_caller]
    pub fn input<I: crate::multiplayer::PlayerInput>(&mut self, input: I) {
        use crate::multiplayer::WriteInput;
        use lightyear::prelude::input::native::{ActionState, InputMarker, InputPlugin};

        /// What the player keeps doing.
        #[derive(Resource)]
        struct Held<I>(I);

        fn write<I: crate::multiplayer::PlayerInput>(
            held: Res<Held<I>>,
            mut mine: Query<&mut ActionState<I>, With<InputMarker<I>>>,
        ) {
            for mut input in &mut mine {
                input.0 = held.0.clone();
            }
        }

        let sent = self.app.is_plugin_added::<InputPlugin<I>>();
        assert!(sent, "the rules need `add_player_input::<{}>()`", type_name::<I>());
        if !self.world().contains_resource::<Held<I>>() {
            self.app.add_systems(FixedPreUpdate, write::<I>.in_set(WriteInput));
        }
        self.world_mut().insert_resource(Held(input));
    }

    /// The only component of this type.
    ///
    /// # Panics
    ///
    /// If there is none, or more than one.
    #[track_caller]
    pub fn one<T: Component>(&mut self) -> &T {
        let tick = self.tick();
        let all = self.all::<T>();
        assert!(all.len() == 1, "there are {} of {} at tick {tick}, not one", all.len(), type_name::<T>());
        all[0]
    }

    /// Every component of this type, in no particular order.
    pub fn all<T: Component>(&mut self) -> Vec<&T> {
        let world = self.app.world_mut();
        world.query::<&T>().iter(world).collect()
    }

    /// This component of something that this copy's own player moves, if there
    /// is any yet.
    #[cfg(feature = "multiplayer")]
    pub fn mine<T: Component>(&mut self) -> Option<&T> {
        let world = self.app.world_mut();
        world.query_filtered::<&T, With<lightyear::prelude::Controlled>>().iter(world).next()
    }

    /// Everything in the game.
    pub fn world(&self) -> &World {
        self.app.world()
    }

    /// Everything in the game, to change it. A game without multiplayer has no
    /// `input`, so this is also how a test plays it.
    pub fn world_mut(&mut self) -> &mut World {
        self.app.world_mut()
    }
}
