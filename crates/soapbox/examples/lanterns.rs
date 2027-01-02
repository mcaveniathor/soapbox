//! Paper lanterns above the pines. Toggle fog in the Esc menu to see each row of trees.
//!
//! `cargo run -p soapbox --example lanterns`

use soapbox::prelude::*;

fn main() -> AppExit {
    Game::new("soapbox_lanterns", "Lanterns", "1")
        .build()
        .insert_state(Screen::Playing)
        .add_systems(Startup, setup)
        .add_systems(Update, drift)
        .run()
}

#[derive(Component)]
struct Lantern {
    x: f32,
    phase: f32,
}

fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut look: ResMut<SceneLook>,
) {
    let twilight = Color::srgb(0.52, 0.38, 0.62);
    look.fog =
        Some(DistanceFog { color: twilight, falloff: FogFalloff::Linear { start: 10.0, end: 51.0 }, ..default() });
    commands.spawn((
        MainCamera,
        Camera3d::default(),
        Camera { clear_color: twilight.into(), ..default() },
        Transform::from_xyz(0.0, 6.0, 0.0),
        FocusDistance(10.0),
    ));

    let moon =
        materials.add(StandardMaterial { emissive: LinearRgba::rgb(2.5, 1.6, 1.1), fog_enabled: false, ..default() });
    commands.spawn((Mesh3d(meshes.add(Sphere::new(4.5))), MeshMaterial3d(moon), Transform::from_xyz(9.0, 19.0, -58.0)));

    // Each row has the same colour. Only distance fog separates the silhouettes.
    let ink = materials.add(StandardMaterial { base_color: Color::srgb(0.025, 0.045, 0.12), unlit: true, ..default() });
    let pine = meshes.add(Cone::new(1.0, 1.0));
    for row in 0..5 {
        let depth = 10.0 + row as f32 * 9.0;
        for i in -32..=32 {
            let x = i as f32 * 1.7;
            let height = 3.5 + row as f32 * 1.3 + 2.5 * (x * 0.19 + row as f32 * 2.0).sin() + (x * 4.7).cos();
            for (drop, width, length) in [(0.0, 0.85, 2.5), (1.0, 1.2, 3.0), (2.0, 2.4, 7.0)] {
                commands.spawn((
                    Mesh3d(pine.clone()),
                    MeshMaterial3d(ink.clone()),
                    Transform::from_xyz(x, height - drop - length * 0.5, -depth)
                        .with_scale(Vec3::new(width, length, width)),
                ));
            }
        }
    }

    let paper =
        materials.add(StandardMaterial { emissive: LinearRgba::rgb(12.0, 2.6, 0.4), fog_enabled: false, ..default() });
    let shade = meshes.add(Cylinder::new(0.22, 0.56));
    let rim = meshes.add(Cylinder::new(0.23, 0.045));
    for i in 0..48 {
        let phase = (i * 37 % 48) as f32 * 0.6;
        let depth = 7.0 + (i * 13 % 23) as f32;
        let x = (i as f32 * 2.4).sin() * depth * 0.65;
        commands
            .spawn((
                Lantern { x, phase },
                Mesh3d(shade.clone()),
                MeshMaterial3d(paper.clone()),
                Transform::from_xyz(x, 0.0, -depth),
            ))
            .with_children(|lantern| {
                for y in [-0.28, 0.28] {
                    lantern.spawn((Mesh3d(rim.clone()), MeshMaterial3d(ink.clone()), Transform::from_xyz(0.0, y, 0.0)));
                }
            });
    }
}

fn drift(time: Res<Time>, mut lanterns: Query<(&Lantern, &mut Transform)>) {
    for (lantern, mut place) in &mut lanterns {
        let breeze = (time.elapsed_secs() * 0.7 + lantern.phase).sin();
        place.translation.x = lantern.x + 0.55 * breeze;
        place.translation.y = (time.elapsed_secs() * 0.7 + lantern.phase) % 28.8 - 8.0;
        place.rotation = Quat::from_rotation_z(breeze * 0.14);
    }
}
