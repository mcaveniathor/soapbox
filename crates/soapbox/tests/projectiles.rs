//! Projectiles take their time, fall if they should, and hit what the shooter
//! led them to.
#![cfg(all(feature = "playtest", feature = "physics-2d", not(feature = "physics-3d")))]

use soapbox::playtest::Playtest;
use soapbox::prelude::*;

/// What a copy was told.
#[derive(Resource, Default)]
struct Seen {
    hits: Vec<ProjectileHit>,
    drawn: usize,
    ends: Vec<ProjectileEnd>,
}

fn watch(app: &mut App) {
    app.init_resource::<Seen>()
        .add_observer(|hit: On<ProjectileHit>, mut seen: ResMut<Seen>| seen.hits.push(*hit))
        .add_observer(|end: On<ProjectileEnd>, mut seen: ResMut<Seen>| seen.ends.push(*end))
        .add_observer(|_: On<Add<FlyingProjectile>>, mut seen: ResMut<Seen>| seen.drawn += 1);
}

const TICK: f32 = 1.0 / 64.0;

/// Alone, 10 metres from a wall and 5 above the floor.
fn range() -> (Playtest, Entity) {
    let mut play = Playtest::new(Game::new("range", "Range", "1"), |app| {
        app.insert_resource(Gravity(Vec2::NEG_Y * 10.0));
        watch(app);
    });
    play.start();
    let world = play.world_mut();
    world.spawn((RigidBody::Static, Collider::rectangle(1.0, 100.0), Position::from_xy(10.5, 0.0)));
    world.spawn((RigidBody::Static, Collider::rectangle(100.0, 1.0), Position::from_xy(0.0, -5.5)));
    #[cfg(feature = "multiplayer")]
    let simulated = Replicate::to_clients(NetworkTarget::All);
    #[cfg(not(feature = "multiplayer"))]
    let simulated = ();
    let shooter = world.spawn((Projectiles::default(), Position::default(), Collider::circle(0.5), simulated)).id();
    play.ticks(4);
    (play, shooter)
}

fn launch(play: &mut Playtest, shooter: Entity, projectile: Projectile) {
    play.world_mut().get_mut::<Projectiles>(shooter).unwrap().launch(projectile);
}

/// Where the only one in the air is drawn.
fn place_of_the_only_one(play: &mut Playtest) -> Vec3 {
    let world = play.world_mut();
    world.query_filtered::<&Transform, With<FlyingProjectile>>().single(world).unwrap().translation
}

/// Seconds until something was hit.
fn wait_for_hit(play: &mut Playtest) -> f32 {
    let start = play.tick();
    play.until("something is hit", 5.0, |world| !world.resource::<Seen>().hits.is_empty());
    (play.tick() - start) as f32 * TICK
}

#[test]
fn a_projectile_takes_time_to_arrive() {
    let (mut play, shooter) = range();
    launch(&mut play, shooter, Projectile::new(Vec2::ZERO, Vec2::X * 20.0).with_kind(3));
    play.ticks(16);
    let half_way = place_of_the_only_one(&mut play).x;
    assert!((4.0..=5.5).contains(&half_way), "at {half_way} after a quarter of a second");
    let took = 0.25 + wait_for_hit(&mut play);
    assert!((took - 0.5).abs() < TICK * 2.0, "took {took} seconds");
    play.ticks(2);
    assert!(play.all::<FlyingProjectile>().is_empty(), "nothing is left to draw");
    let seen = play.world().resource::<Seen>();
    let hit = seen.hits[0];
    assert!(hit.at.distance(Vec2::new(10.0, 0.0)) < 0.01, "it flew straight, to {}", hit.at);
    assert_eq!((hit.shooter, hit.normal, hit.projectile.kind), (shooter, Vec2::NEG_X, 3));
    assert_eq!((seen.hits.len(), seen.drawn, seen.ends.len()), (1, 1, 1));
    assert!(seen.ends[0].at.distance(hit.at) < 0.01);
}

#[test]
fn gravity_pulls_it_down() {
    let (mut play, shooter) = range();
    let thrown = Projectile::new(Vec2::ZERO, Vec2::X * 6.0).with_gravity(1.0);
    launch(&mut play, shooter, thrown);
    // Five metres down takes a second at 10 m/s².
    let took = wait_for_hit(&mut play);
    assert!((took - 1.0).abs() < TICK * 2.0, "took {took} seconds");
    let hit = play.world().resource::<Seen>().hits[0];
    assert!(hit.at.distance(Vec2::new(6.0, -5.0)) < 0.05, "it landed at {}", hit.at);
    assert!(hit.velocity.distance(Vec2::new(6.0, -10.0)) < 0.1, "at {}", hit.velocity);
}

#[test]
fn it_does_not_last_for_ever() {
    let (mut play, shooter) = range();
    launch(&mut play, shooter, Projectile::new(Vec2::ZERO, Vec2::X * 4.0).with_lifetime(0.5));
    play.ticks(48);
    let seen = play.world().resource::<Seen>();
    assert_eq!((seen.hits.len(), seen.drawn, seen.ends.len()), (0, 1, 1));
    assert_eq!(seen.ends[0].normal, None);
    assert!(seen.ends[0].at.distance(Vec2::X * 2.0) < 0.01);
    assert!(play.all::<FlyingProjectile>().is_empty());
}

#[test]
fn a_point_blank_shot_still_shows_its_end() {
    let (mut play, shooter) = range();
    launch(&mut play, shooter, Projectile::new(Vec2::X * 9.99, Vec2::X * 500.0));
    play.ticks(4);
    let seen = play.world().resource::<Seen>();
    assert_eq!((seen.hits.len(), seen.ends.len()), (1, 1));
}

#[test]
fn what_is_in_the_air_goes_with_its_shooter() {
    let (mut play, shooter) = range();
    launch(&mut play, shooter, Projectile::new(Vec2::ZERO, Vec2::X * 2.0));
    play.ticks(8);
    assert_eq!(play.all::<FlyingProjectile>().len(), 1);
    play.world_mut().despawn(shooter);
    play.ticks(2);
    assert!(play.all::<FlyingProjectile>().is_empty());
}

#[cfg(feature = "direct-connect")]
mod online {
    use std::time::Duration;

    use serde::{Deserialize, Serialize};
    use soapbox::multiplayer::{BadNetwork, MultiplayerSettings};
    use soapbox::playtest::OnlinePlaytest;

    use super::*;

    /// Runs up and down, far away.
    #[derive(Component, Serialize, Deserialize, Clone, PartialEq, Debug)]
    struct Runner;

    /// Fire at this height, or not at all.
    #[derive(Serialize, Deserialize, Reflect, Clone, PartialEq, Debug, Default, MapEntities)]
    struct Aim(Option<f32>);

    /// Shots this copy launched, also those that are played again after a correction.
    #[derive(Resource, Default)]
    struct Launches(std::collections::HashSet<u32>);

    /// Whether to fire at all.
    #[derive(Resource, Default)]
    struct Firing(bool);

    const FAR: f32 = 30.0;
    const FAST: f32 = 60.0;
    const RUN: f32 = 10.0;

    fn rules(app: &mut App) {
        app.component::<Runner>().replicate();
        app.add_player_input::<Aim>()
            .init_resource::<Launches>()
            .init_resource::<Firing>()
            .insert_resource(Gravity(Vec2::ZERO));
        app.add_observer(
            |joined: On<Add<Player>>, players: Query<&Player>, s: Res<Session>, mut commands: Commands| {
                let player = players.get(joined.entity).unwrap();
                // Behind where shots start.
                if s.in_charge() {
                    commands.spawn((
                        Projectiles::default(),
                        RigidBody::Kinematic,
                        Collider::circle(1.0),
                        Position::from_xy(-5.0 * (1.0 + player.slot as f32), 0.0),
                        player.owns(),
                    ));
                }
            },
        );
        app.add_observer(|added: On<Add<Runner>>, mut commands: Commands| {
            commands.entity(added.entity).insert((Collider::circle(1.0), Shootable));
        });
        app.add_systems(OnEnter(Screen::Playing), |mut commands: Commands| {
            commands.spawn((RigidBody::Static, Collider::rectangle(1.0, 200.0), Position::from_xy(FAR + 10.5, 0.0)));
        });
        app.add_systems(FixedUpdate, (run, shoot).chain());
    }

    fn run(mut runners: Query<(&Position, &mut LinearVelocity), (With<Runner>, With<RigidBody>)>) {
        for (position, mut velocity) in &mut runners {
            if position.y.abs() > 20.0 {
                velocity.y = -RUN * position.y.signum();
            }
        }
    }

    fn shoot(
        mut guns: Query<(&ActionState<Aim>, &mut Projectiles), Simulated>,
        mut launches: ResMut<Launches>,
        time: Res<soapbox::multiplayer::lightyear::prelude::LocalTimeline>,
    ) {
        for (aim, mut projectiles) in &mut guns {
            let Some(y) = aim.0.0 else { continue };
            projectiles.launch(Projectile::new(Vec2::new(0.0, y), Vec2::X * FAST));
            launches.0.insert(time.tick().0);
        }
    }

    /// Lead the runner, going by where this copy shows it.
    fn aim(
        runners: Query<&Position, With<Runner>>,
        mut input: Query<&mut ActionState<Aim>, With<InputMarker<Aim>>>,
        firing: Res<Firing>,
        mut before: Local<(f32, f32)>,
        mut tick: Local<u32>,
    ) {
        *tick += 1;
        let Some(y) = runners.iter().next().map(|p| p.y) else { return };
        // With two ticks in a frame, it stands still for the second.
        if y != before.0 {
            *before = (y, (y - before.0).signum());
        }
        let lead = y + before.1 * RUN * (FAR - 1.0) / FAST;
        for mut input in &mut input {
            // Not where it is about to turn around.
            input.0 = Aim(Some(lead).filter(|lead| firing.0 && tick.is_multiple_of(16) && lead.abs() < 18.0));
        }
    }

    fn copy(shoots: bool) -> Playtest {
        let mut copy = Playtest::new(Game::new("projectiles", "Projectiles", "1"), |app| {
            rules(app);
            watch(app);
            if shoots {
                app.add_input_systems(aim);
            }
        });
        copy.world_mut().resource_mut::<MultiplayerSettings>().bad_network =
            Some(BadNetwork { delay: Duration::from_millis(50), jitter: Duration::from_millis(3), loss: 0.01 });
        copy
    }

    /// The copy in charge says so when it is long past there on the screen.
    #[test]
    fn a_shooter_sees_the_end_that_only_the_host_knew_of() {
        let mut copies = [copy(false), copy(false)];
        for copy in &mut copies {
            copy.world_mut().resource_mut::<MultiplayerSettings>().bad_network =
                Some(BadNetwork { delay: Duration::from_millis(100), jitter: Duration::ZERO, loss: 0.0 });
        }
        let mut online = OnlinePlaytest::of(copies);
        online.host();
        online.join(1);
        online.start();
        online[0].world_mut().spawn((RigidBody::Static, Collider::rectangle(1.0, 200.0), Position::from_xy(5.5, 0.0)));
        // Nothing else stops them on the shooter's copy.
        let theirs = online[1].world_mut();
        let mut bodies = theirs.query::<(Entity, &RigidBody)>();
        let walls: Vec<_> =
            bodies.iter(theirs).filter(|(_, b)| **b == RigidBody::Static).map(|(wall, _)| wall).collect();
        for wall in walls {
            theirs.despawn(wall);
        }
        online.run(2.0);
        online[1].input(Aim(Some(0.0)));
        online.run(0.1);
        online[1].input(Aim(None));
        online.run(1.5);
        let seen = online[1].world().resource::<Seen>();
        assert!(seen.drawn > 0 && seen.ends.len() == seen.drawn, "{} of {} end", seen.ends.len(), seen.drawn);
        assert!(seen.ends.iter().all(|end| end.at.x < 5.1), "{:?}", seen.ends);
    }

    #[test]
    fn everyone_sees_the_same_projectiles() {
        // The first hosts, the second shoots, and the third watches.
        let mut online = OnlinePlaytest::of([copy(false), copy(true), copy(false)]);
        online.host();
        online.join(1);
        online.join(2);
        online.start();
        online[0].world_mut().spawn((
            Runner,
            RigidBody::Kinematic,
            Position::from_xy(FAR, 0.0),
            LinearVelocity(Vec2::Y * RUN),
            Replicate::to_clients(NetworkTarget::All),
            soapbox::multiplayer::lightyear::prelude::InterpolationTarget::to_clients(NetworkTarget::All),
        ));
        // Clocks settle first, and the last ones arrive.
        online.run(2.0);
        online[1].world_mut().resource_mut::<Firing>().0 = true;
        online.run(5.0);
        online[1].world_mut().resource_mut::<Firing>().0 = false;
        online.run(1.5);
        let runner = online[0].world_mut().query_filtered::<Entity, With<Runner>>().single(online[0].world()).unwrap();
        let hits = online[0].world().resource::<Seen>().hits.clone();
        let (on, off): (Vec<_>, Vec<_>) = hits.into_iter().partition(|hit| hit.target == runner);
        println!("{} hit the runner, {} the wall", on.len(), off.len());
        assert!(on.len() >= 8, "only {} hits", on.len());
        assert!(off.len() <= 1, "{} hit and {} missed", on.len(), off.len());
        let launches = online[1].world().resource::<Launches>().0.len();
        for (i, copy) in (&mut online).into_iter().enumerate() {
            let seen = copy.world().resource::<Seen>();
            let met = seen.ends.iter().filter(|end| end.at.x < FAR + 1.0).count();
            println!("copy {i} drew {} of {launches}, saw {} end, {met} at the runner", seen.drawn, seen.ends.len());
            // An input can arrive too late for the copy in charge.
            assert!(seen.drawn.abs_diff(launches) <= 1, "copy {i} drew {} of {launches}", seen.drawn);
            assert!(seen.ends.len().abs_diff(launches) <= 1, "copy {i} saw {} of {launches} end", seen.ends.len());
            assert!(met.abs_diff(on.len()) <= 1, "copy {i} saw {met} of {} hits", on.len());
            assert_eq!(i == 0, !seen.hits.is_empty(), "only the copy in charge decides");
        }
    }
}
