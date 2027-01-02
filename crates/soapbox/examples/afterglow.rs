//! Afterglow. Turn on ray tracing under Esc → Settings → Quality.
//! Look for the light panels in the spheres and the spheres in the floor.
//!
//! `cargo run -p soapbox --example afterglow -F ray-tracing`

use soapbox::prelude::*;
use std::f32::consts::FRAC_PI_2;

fn main() -> AppExit {
    Game::new("soapbox_afterglow", "Afterglow", "1")
        .build()
        .insert_state(Screen::Playing)
        .add_systems(Startup, gallery)
        .run()
}

fn gallery(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>) {
    commands.spawn((
        MainCamera,
        Camera3d::default(),
        Transform::from_xyz(0.0, 1.65, 6.5).looking_at(Vec3::Y * 1.4, Vec3::Y),
        FocusDistance(6.5),
    ));
    // The same studio light picks out the shapes in both rendering modes.
    commands.spawn((PointLight { intensity: 85_000.0, radius: 0.6, ..default() }, Transform::from_xyz(-2.0, 4.7, 3.0)));

    let stone = materials.add(Color::srgb(0.19, 0.21, 0.29));
    let floor = materials.add(StandardMaterial {
        base_color: Color::srgb(0.34, 0.38, 0.46),
        metallic: 0.7,
        perceptual_roughness: 0.11,
        ..default()
    });
    let cube = meshes.add(Cuboid::default());
    let mut block = |at, size, material| {
        commands.spawn((
            Mesh3d(cube.clone()),
            MeshMaterial3d(material),
            Transform::from_translation(at).with_scale(size),
        ));
    };
    block(Vec3::new(0.0, -0.1, -5.0), Vec3::new(9.0, 0.2, 26.0), floor);
    block(Vec3::new(0.0, 3.0, -17.0), Vec3::new(9.0, 6.0, 0.2), stone.clone());
    for side in [-1.0, 1.0] {
        for i in 0..24 {
            block(Vec3::new(side * 4.2, 3.0, 6.0 - i as f32), Vec3::new(0.4, 6.0, 0.92), stone.clone());
        }
    }

    // The panels sit outside the camera's field of view but the metal reflects them.
    block(Vec3::new(0.0, 3.0, 7.5), Vec3::new(9.0, 6.0, 0.2), stone.clone());
    for (side, emissive) in [(-1.0, LinearRgba::rgb(20.0, 2400.0, 4200.0)), (1.0, LinearRgba::rgb(4800.0, 650.0, 90.0))]
    {
        let panel = materials.add(StandardMaterial { emissive, ..default() });
        for z in [3.5, 5.0, 6.5] {
            block(Vec3::new(side * 3.8, 2.6, z), Vec3::new(0.15, 4.8, 0.8), panel.clone());
        }
    }

    // No hidden lights along the arches. Their colour reaches other surfaces through rays.
    let neon = [LinearRgba::rgb(0.3, 17.0, 24.0), LinearRgba::rgb(32.0, 4.0, 0.6)]
        .map(|emissive| materials.add(StandardMaterial { emissive, ..default() }));
    let arch = meshes.add(Torus::new(3.46, 3.6).mesh().major_resolution(128));
    for i in 0..7 {
        commands.spawn((
            Mesh3d(arch.clone()),
            MeshMaterial3d(neon[i % 2].clone()),
            Transform::from_xyz(0.0, 0.8, 1.6 - i as f32 * 3.0).with_rotation(Quat::from_rotation_x(FRAC_PI_2)),
        ));
    }

    let sphere = meshes.add(Sphere::new(1.0).mesh().uv(128, 64));
    for (x, z, radius, color) in [
        (-0.45, 0.0, 1.23, Color::srgb(0.88, 0.92, 1.0)),
        (1.55, 0.65, 0.76, Color::srgb(1.0, 0.66, 0.27)),
        (-1.95, 1.35, 0.42, Color::srgb(0.95, 0.38, 0.26)),
    ] {
        let metal = materials.add(StandardMaterial {
            base_color: color,
            metallic: 1.0,
            perceptual_roughness: 0.08,
            ..default()
        });
        commands.spawn((
            Mesh3d(sphere.clone()),
            MeshMaterial3d(metal),
            Transform::from_xyz(x, radius, z).with_scale(Vec3::splat(radius)),
        ));
    }
}
