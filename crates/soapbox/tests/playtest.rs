//! Playing a game in a test does the same every time.
#![cfg(feature = "playtest")]

use soapbox::playtest::Playtest;
use soapbox::prelude::*;

#[derive(Component)]
struct Ball(f32);

/// A ball that falls 2 metres a second, from a random height.
fn falling(app: &mut App) {
    app.add_systems(OnEnter(Screen::Playing), |seed: Res<Seed>, mut commands: Commands| {
        commands.spawn(Ball(Rng::new(seed.0).range_f32(5.0, 10.0)));
    });
    app.add_systems(FixedUpdate, |time: Res<Time>, mut balls: Query<&mut Ball>| {
        for mut ball in &mut balls {
            ball.0 -= 2.0 * time.delta_secs();
        }
    });
}

fn play_falling() -> Playtest {
    let mut play = Playtest::new(Game::new("test", "Test", "1"), falling);
    play.start();
    play
}

#[test]
fn ticks_are_counted_exactly() {
    let mut play = play_falling();
    let (tick, height) = (play.tick(), play.one::<Ball>().0);
    play.ticks(64);
    assert_eq!(play.tick(), tick + 64);
    assert!((height - play.one::<Ball>().0 - 2.0).abs() < 0.001);
}

#[test]
fn it_waits_until_something_is_true() {
    let mut play = play_falling();
    let height = play.one::<Ball>().0;
    let start = play.tick();
    play.until("the ball lands", 10.0, |world| world.query::<&Ball>().iter(world).all(|ball| ball.0 <= 0.0));
    let seconds = (play.tick() - start) as f32 / 64.0;
    assert!((seconds - height / 2.0).abs() < 0.05, "{seconds} seconds for {height} metres");
}

#[test]
#[should_panic(expected = "waited 2 seconds until pigs fly")]
fn it_says_what_never_happened() {
    play_falling().until("pigs fly", 2.0, |_| false);
}

#[test]
#[should_panic(expected = "stands still")]
fn it_notices_a_paused_game() {
    let mut play = play_falling();
    play.world_mut().resource_mut::<Time<Virtual>>().pause();
    play.ticks(1);
}

#[test]
#[should_panic(expected = "there are 0 of")]
fn it_says_what_is_missing() {
    Playtest::new(Game::new("test", "Test", "1"), falling).one::<Ball>();
}

#[test]
fn a_seed_is_a_game() {
    let height = |seed: u64| {
        let mut play = Playtest::new(Game::new("test", "Test", "1"), falling);
        play.world_mut().insert_resource(Seed(seed));
        play.start();
        play.one::<Ball>().0
    };
    assert_eq!(height(1), play_falling().one::<Ball>().0);
    assert_ne!(height(1), height(2));
}

/// Balls that knock each other about, with a player in between.
#[cfg(any(feature = "physics-2d", feature = "physics-3d"))]
mod physics {
    use std::time::Duration;

    // With both kinds of physics, the prelude has neither.
    #[cfg(all(feature = "physics-2d", feature = "physics-3d"))]
    use soapbox::physics::d3::avian::prelude::*;

    use super::*;

    #[cfg(not(feature = "physics-3d"))]
    mod kind {
        pub type Vector = bevy::math::Vec2;
        pub fn at(x: f32, y: f32) -> Vector {
            Vector::new(x, y)
        }
        pub fn ball() -> super::Collider {
            super::Collider::circle(1.0)
        }
    }
    #[cfg(feature = "physics-3d")]
    mod kind {
        pub type Vector = bevy::math::Vec3;
        /// Not quite in one plane, so that all three dimensions matter.
        pub fn at(x: f32, y: f32) -> Vector {
            Vector::new(x, y, (x + y) * 0.05)
        }
        pub fn ball() -> super::Collider {
            super::Collider::sphere(1.0)
        }
    }
    use kind::*;

    /// What the player pushes.
    #[derive(Component)]
    struct Pusher;

    #[cfg(feature = "multiplayer")]
    mod online {
        use bevy::ecs::entity::MapEntities;
        use serde::{Deserialize, Serialize};

        use super::*;

        #[derive(Serialize, Deserialize, Reflect, Clone, PartialEq, Debug, Default)]
        pub struct Steer(pub f32);

        impl MapEntities for Steer {
            fn map_entities<M: EntityMapper>(&mut self, _: &mut M) {}
        }

        pub fn rules(app: &mut App) {
            app.add_player_input::<Steer>();
            app.add_observer(|enters: On<PlayerEnters>, mut commands: Commands| {
                commands.spawn((Pusher, RigidBody::Dynamic, ball(), Position(at(0.0, 0.0)), enters.player.owns()));
            });
            app.add_systems(
                FixedUpdate,
                |mut mine: Query<(&mut LinearVelocity, &ActionState<Steer>), (With<Pusher>, Simulated)>| {
                    for (mut velocity, steer) in &mut mine {
                        velocity.0 = at(steer.0.0 * 6.0, 0.0);
                    }
                },
            );
        }
    }

    fn rules(app: &mut App) {
        app.insert_resource(Gravity(Vector::ZERO));
        app.add_systems(OnEnter(Screen::Playing), |mut commands: Commands| {
            for i in 0..12u8 {
                let place = at(4.0 + f32::from(i % 4) * 2.01, f32::from(i / 4) * 2.02 - 2.0);
                commands.spawn((RigidBody::Dynamic, ball(), Position(place)));
            }
            #[cfg(not(feature = "multiplayer"))]
            commands.spawn((Pusher, RigidBody::Dynamic, ball(), Position(at(0.0, 0.0)), LinearVelocity(at(6.0, 0.0))));
        });
        #[cfg(feature = "multiplayer")]
        online::rules(app);
    }

    /// Where everything is after a few seconds, to the last bit.
    fn outcome(wait: Duration) -> Vec<Vec<u32>> {
        let mut play = Playtest::new(Game::new("test", "Test", "1"), rules);
        #[cfg(feature = "multiplayer")]
        play.input(online::Steer(1.0));
        play.start();
        for _ in 0..192 {
            play.ticks(1);
            std::thread::sleep(wait);
        }
        let world = play.world_mut();
        let pushed = world.query_filtered::<&Position, With<Pusher>>().single(world).unwrap().x;
        assert!(pushed > 3.0, "the player only got to {pushed}");
        let moved = play.all::<LinearVelocity>().iter().filter(|v| v.length() > 0.1).count();
        assert!(moved > 4, "only {moved} moved, so this shows nothing");
        let mut places: Vec<Vec<u32>> =
            play.all::<Position>().iter().map(|at| at.to_array().map(f32::to_bits).to_vec()).collect();
        assert_eq!(places.len(), 13);
        places.sort();
        places
    }

    #[test]
    fn physics_repeats_exactly_however_slow_the_computer_is() {
        let first = outcome(Duration::ZERO);
        for wait in [0, 0, 0, 2, 5, 9] {
            assert!(outcome(Duration::from_millis(wait)) == first, "waiting {wait} ms per tick changed the result");
        }
    }
}
