//! Floating brass rings. Try changing bloom and shadows in the Esc menu.
//!
//! `cargo run -p soapbox --example gyroscope`

use soapbox::prelude::*;

fn main() -> AppExit {
    Game::new("soapbox_gyroscope", "Gyroscope", "1")
        .build()
        .insert_state(Screen::Playing)
        .add_systems(Startup, setup)
        .add_systems(Update, spin)
        .run()
}

#[derive(Component)]
struct Spin(f32);

fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut look: ResMut<SceneLook>,
) {
    look.shadow_distance = 15.0;
    commands.spawn((
        MainCamera,
        Camera3d::default(),
        Camera { clear_color: Color::srgb(0.015, 0.022, 0.06).into(), ..default() },
        Transform::from_xyz(0.0, 1.8, 7.0).looking_at(Vec3::NEG_Y * 0.3, Vec3::Y),
        FocusDistance(7.0),
    ));
    commands.spawn((
        KeyLight,
        DirectionalLight { illuminance: 5500.0, ..default() },
        Transform::from_xyz(-4.0, 5.0, -2.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));

    let brass = materials.add(StandardMaterial {
        base_color: Color::srgb(0.96, 0.58, 0.21),
        metallic: 0.65,
        perceptual_roughness: 0.32,
        ..default()
    });
    let glow = materials.add(StandardMaterial { emissive: LinearRgba::rgb(3.0, 38.0, 52.0), ..default() });
    // The emissive surface blooms. The point light lights the brass and floor.
    commands.spawn((
        Mesh3d(meshes.add(Sphere::new(0.54))),
        MeshMaterial3d(glow.clone()),
        PointLight { color: Color::srgb(0.28, 0.9, 1.0), intensity: 95_000.0, ..default() },
    ));

    let bead = meshes.add(Sphere::new(0.09));
    for (i, speed) in [0.45, -0.7, 1.0].into_iter().enumerate() {
        let radius = 2.1 - i as f32 * 0.48;
        commands
            .spawn((
                Spin(speed),
                Mesh3d(meshes.add(Torus::new(radius - 0.055, radius + 0.055).mesh().major_resolution(128))),
                MeshMaterial3d(brass.clone()),
                Transform::from_rotation(Quat::from_rotation_z(0.7 + i as f32 * 0.9)),
            ))
            .with_children(|ring| {
                for side in [-radius, radius] {
                    ring.spawn((
                        Mesh3d(bead.clone()),
                        MeshMaterial3d(glow.clone()),
                        Transform::from_xyz(side, 0.0, 0.0),
                    ));
                }
            });
    }

    commands.spawn((
        Mesh3d(meshes.add(Cylinder::new(3.6, 0.3).mesh().resolution(128))),
        MeshMaterial3d(materials.add(Color::srgb(0.085, 0.13, 0.22))),
        Transform::from_xyz(0.0, -2.55, 0.0),
    ));
    for radius in [2.6, 2.7, 3.5] {
        commands.spawn((
            Mesh3d(meshes.add(Torus::new(radius - 0.018, radius + 0.018).mesh().major_resolution(128))),
            MeshMaterial3d(brass.clone()),
            Transform::from_xyz(0.0, -2.4, 0.0),
        ));
    }
}

fn spin(time: Res<Time>, mut rings: Query<(&Spin, &mut Transform)>) {
    for (speed, mut ring) in &mut rings {
        ring.rotate_y(0.22 * time.delta_secs());
        ring.rotate_local_x(speed.0 * time.delta_secs());
    }
}
