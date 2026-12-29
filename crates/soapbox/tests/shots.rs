//! Shots land where they were aimed, whatever the network is like.
#![cfg(all(feature = "direct-connect", feature = "playtest", feature = "physics-2d", not(feature = "physics-3d")))]

use std::time::Duration;

use bevy::ecs::entity::MapEntities;
use serde::{Deserialize, Serialize};
use soapbox::multiplayer::{BadNetwork, MultiplayerSettings, WriteInput};
use soapbox::playtest::{OnlinePlaytest, Playtest};
use soapbox::prelude::*;

/// Runs along a wall, never stopping.
#[derive(Component, Serialize, Deserialize, Clone, PartialEq, Debug)]
struct Runner;

#[derive(Component, Serialize, Deserialize, Clone, PartialEq, Debug)]
struct Gun;

/// Fire at this height, or not at all.
#[derive(Serialize, Deserialize, Reflect, Clone, PartialEq, Debug, Default)]
struct Aim(Option<f32>);

impl MapEntities for Aim {
    fn map_entities<M: EntityMapper>(&mut self, _: &mut M) {}
}

/// What each copy thinks the shots did, and what the copy in charge would
/// have thought without making up for the delay.
#[derive(Resource, Default)]
struct Score {
    hits: usize,
    misses: usize,
    hits_where_it_is_now: usize,
}

const FAR: f32 = 100.0;

fn rules(app: &mut App) {
    app.component::<Runner>().replicate();
    app.component::<Gun>().replicate();
    app.add_player_input::<Aim>().init_resource::<Score>().insert_resource(Gravity(Vec2::ZERO));
    app.add_observer(|joined: On<Add<Player>>, players: Query<&Player>, s: Res<Session>, mut commands: Commands| {
        let player = players.get(joined.entity).unwrap();
        if s.in_charge() {
            commands.spawn((Gun, RigidBody::Kinematic, Collider::circle(1.0), Position::default(), player.owns()));
        }
    });
    app.add_observer(|added: On<Add<Runner>>, mut commands: Commands| {
        commands.entity(added.entity).insert((Collider::circle(1.0), Shootable));
    });
    app.add_systems(FixedUpdate, (run, shoot).chain());
}

fn run(mut runners: Query<(&Position, &mut LinearVelocity), (With<Runner>, With<RigidBody>)>) {
    for (position, mut velocity) in &mut runners {
        if position.y.abs() > 20.0 {
            velocity.y = -40.0 * position.y.signum();
        }
    }
}

fn shoot(
    guns: Query<(Entity, &ActionState<Aim>), (With<Gun>, Simulated)>,
    shots: Shots,
    space: SpatialQuery,
    runners: Query<(), With<Runner>>,
    mut score: ResMut<Score>,
) {
    for (gun, aim) in &guns {
        let Some(y) = aim.0.0 else { continue };
        let from = Vec2::new(0.0, y);
        match shots.ray(gun, from, Dir2::X, FAR * 2.0) {
            Some(hit) if runners.contains(hit.entity) => score.hits += 1,
            _ => score.misses += 1,
        }
        let now = space.cast_ray_predicate(from, Dir2::X, FAR * 2.0, true, &default(), &|e| e != gun);
        score.hits_where_it_is_now += usize::from(now.is_some_and(|hit| runners.contains(hit.entity)));
    }
}

/// Aim at the runner exactly where this copy shows it.
fn aim(
    runners: Query<&Position, With<Runner>>,
    mut input: Query<&mut ActionState<Aim>, With<InputMarker<Aim>>>,
    mut tick: Local<u32>,
) {
    *tick += 1;
    for mut input in &mut input {
        input.0 = Aim(runners.iter().next().filter(|_| tick.is_multiple_of(8)).map(|p| p.y));
    }
}

fn copy(shoots: bool) -> Playtest {
    let mut copy = Playtest::new(Game::new("shots", "Shots", "1"), |app| {
        rules(app);
        if shoots {
            app.add_systems(FixedPreUpdate, aim.in_set(WriteInput));
        }
    });
    copy.world_mut().resource_mut::<MultiplayerSettings>().bad_network =
        Some(BadNetwork { delay: Duration::from_millis(50), jitter: Duration::from_millis(3), loss: 0.0 });
    copy
}

#[test]
fn shots_land_where_they_were_aimed() {
    let mut online = OnlinePlaytest::of([copy(false), copy(true)]);
    online.host();
    online.join(1);
    online.start();
    online[0].world_mut().spawn((
        Runner,
        RigidBody::Kinematic,
        Position::from_xy(FAR, 0.0),
        LinearVelocity(Vec2::Y * 40.0),
        Replicate::to_clients(NetworkTarget::All),
        soapbox::multiplayer::lightyear::prelude::InterpolationTarget::to_clients(NetworkTarget::All),
    ));
    // Clocks settle, then count.
    online.run(2.0);
    *online[0].world_mut().resource_mut::<Score>() = Score::default();
    online.run(4.0);
    let score = online[0].world().resource::<Score>();
    let shots = score.hits + score.misses;
    println!("{} of {shots} hit; {} would have without help", score.hits, score.hits_where_it_is_now);
    assert!(shots >= 25, "only {shots} shots arrived");
    assert!(score.hits as f32 >= shots as f32 * 0.9, "{} of {shots} hit", score.hits);
    assert!((score.hits_where_it_is_now as f32) < shots as f32 * 0.3, "the delay should matter in this test");
}
