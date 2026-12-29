//! A room with a window, to look at what the graphics settings do. Ray
//! tracing shows best here: the lamp glows, and the red wall tints the floor.
//!
//! `cargo run -p soapbox --example room -F ray-tracing`

use soapbox::prelude::*;

fn main() -> AppExit {
    Game::new("soapbox_room", "Room", "1").build().add_systems(Startup, setup).add_systems(Update, turn).run()
}

#[derive(Component)]
struct Turns;

fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut look: ResMut<SceneLook>,
) {
    look.shadow_distance = 20.0;
    commands.spawn((
        MainCamera,
        Camera3d::default(),
        Transform::from_xyz(0.0, 2.4, 7.5).looking_at(Vec3::Y * 1.6, Vec3::Y),
        FocusDistance(6.0),
    ));
    commands.spawn((
        KeyLight,
        DirectionalLight { illuminance: 8000.0, ..default() },
        Transform::from_xyz(4.0, 5.0, 3.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    let mut block = |size: Vec3, at: Vec3, color: Color| {
        commands
            .spawn((
                Mesh3d(meshes.add(Cuboid::from_size(size))),
                MeshMaterial3d(materials.add(StandardMaterial { perceptual_roughness: 0.9, ..color.into() })),
                Transform::from_translation(at),
            ))
            .id()
    };
    let wall = Color::srgb(0.8, 0.78, 0.74);
    block(Vec3::new(8.0, 0.2, 8.0), Vec3::new(0.0, -0.1, 0.0), wall);
    block(Vec3::new(8.0, 4.0, 0.2), Vec3::new(0.0, 2.0, -4.0), wall);
    block(Vec3::new(0.2, 4.0, 8.0), Vec3::new(-4.0, 2.0, 0.0), Color::srgb(0.8, 0.15, 0.1));
    block(Vec3::new(0.2, 1.0, 8.0), Vec3::new(4.0, 0.5, 0.0), Color::srgb(0.1, 0.5, 0.2));
    block(Vec3::new(1.4, 1.4, 1.4), Vec3::new(-1.6, 0.7, -1.0), wall);
    let turning = block(Vec3::new(1.0, 2.2, 1.0), Vec3::new(1.2, 1.1, -1.6), Color::srgb(0.9, 0.7, 0.3));
    commands.entity(turning).insert(Turns);
    commands.spawn((
        Mesh3d(meshes.add(Sphere::new(0.35))),
        MeshMaterial3d(materials.add(StandardMaterial { emissive: LinearRgba::rgb(300.0, 180.0, 60.0), ..default() })),
        Transform::from_xyz(-2.6, 2.2, -2.4),
    ));
}

fn turn(time: Res<Time>, mut turning: Query<&mut Transform, With<Turns>>) {
    for mut place in &mut turning {
        place.rotate_y(time.delta_secs() * 0.5);
    }
}
