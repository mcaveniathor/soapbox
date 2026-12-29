//! The core on its own, as a dedicated server would use it. Runs the same
//! with every feature on and with none.

use soapbox::prelude::*;

#[derive(Resource, Default)]
struct Ticks(u32);

#[test]
fn runs_without_a_window_until_told_to_stop() {
    let mut app = Game::new("soapbox_test", "Test", "1.0").tick_rate(200.0).build_dedicated();
    app.init_resource::<Ticks>().add_systems(
        Update,
        |mut ticks: ResMut<Ticks>,
         screen: Res<State<Screen>>,
         game: Res<GameInfo>,
         mut exit: MessageWriter<AppExit>| {
            assert_eq!(*screen.get(), Screen::Playing);
            assert_eq!(game.title, "Test");
            ticks.0 += 1;
            if ticks.0 == 20 {
                exit.write(AppExit::Success);
            }
        },
    );
    let start = std::time::Instant::now();
    assert!(app.run().is_success());
    // 20 ticks at 200 per second: it waits between them instead of spinning.
    assert!(start.elapsed().as_millis() >= 80, "{:?}", start.elapsed());
}

/// Servers load levels too, whose colliders are made from meshes.
#[cfg(feature = "physics-3d")]
#[test]
fn things_land_on_a_mesh_without_a_window() {
    use soapbox::physics::d3::avian::prelude::{Collider, ColliderConstructor, Position, RigidBody};

    let mut app = Game::new("soapbox_test", "Test", "1.0").build_dedicated();
    let ground = app.world_mut().resource_mut::<Assets<Mesh>>().add(Cuboid::new(10.0, 1.0, 10.0));
    app.world_mut().spawn((
        Mesh3d(ground),
        RigidBody::Static,
        ColliderConstructor::TrimeshFromMesh,
        Transform::default(),
        Position::default(),
    ));
    let ball = app.world_mut().spawn((RigidBody::Dynamic, Collider::sphere(0.5), Position(Vec3::Y * 2.0))).id();
    app.finish();
    app.cleanup();
    let start = std::time::Instant::now();
    while start.elapsed().as_secs_f32() < 2.0 {
        app.update();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let height = app.world().get::<Position>(ball).unwrap().y;
    assert!((height - 1.0).abs() < 0.05, "{height}");
}
