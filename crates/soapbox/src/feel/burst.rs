//! Particles that fly off and shrink away.

use bevy::ecs::system::SystemParam;
#[cfg(feature = "3d")]
use bevy::light::{NotShadowCaster, NotShadowReceiver};
#[cfg(feature = "3d")]
use bevy::platform::collections::HashMap;
use bevy::prelude::*;

use crate::rng::Rng;
use crate::scene::MainCamera;
#[cfg(feature = "3d")]
use crate::scene::NotRayTraced;

/// The most particles at a time. More than this is only a blur.
const MOST: usize = 4000;

/// A handful of particles that fly off from one place. They are flat squares
/// on a 2D camera and small balls that shine by themselves on a 3D one.
///
/// Speeds and sizes are in the units of the world, so numbers that suit a 2D
/// game with pixels are far too large for a 3D game with metres.
///
/// ```
/// # use soapbox::prelude::*;
/// // Sparks that bounce back from a wall to the left, in a 3D game.
/// let sparks = Burst::new(Color::srgb(1.0, 0.8, 0.3), 12, 6.0, 0.04)
///     .towards(Vec3::X, 0.6)
///     .falling(Vec3::NEG_Y * 9.8)
///     .lasting(0.4);
/// ```
#[derive(Clone, Debug)]
pub struct Burst {
    /// Their colour. In 3D it can be brighter than white, to glow with bloom.
    pub color: Color,
    /// How many there are.
    pub count: u32,
    /// How fast the fastest fly off, per second.
    pub speed: f32,
    /// How large they start.
    pub size: f32,
    /// Which way they go. Zero is all ways.
    pub towards: Vec3,
    /// How far from that they stray, in radians.
    pub spread: f32,
    /// What pulls at them, per second and per second.
    pub falling: Vec3,
    /// How many seconds the last of them takes to disappear.
    pub lasting: f32,
}

impl Burst {
    /// Particles that go all ways and are gone in half a second.
    pub fn new(color: Color, count: u32, speed: f32, size: f32) -> Self {
        Self { color, count, speed, size, towards: Vec3::ZERO, spread: 0.0, falling: Vec3::ZERO, lasting: 0.5 }
    }

    /// Only go this way, and at most this many radians off it.
    pub fn towards(self, towards: Vec3, spread: f32) -> Self {
        Self { towards, spread, ..self }
    }

    /// Get pulled this way, such as down.
    pub fn falling(self, falling: Vec3) -> Self {
        Self { falling, ..self }
    }

    /// Be gone after this many seconds.
    pub fn lasting(self, seconds: f32) -> Self {
        Self { lasting: seconds, ..self }
    }

    /// Which way one of them goes.
    fn way(&self, rng: &mut Rng, flat: bool) -> Vec3 {
        use std::f32::consts::{PI, TAU};
        let towards = if flat { self.towards.with_z(0.0) } else { self.towards }.normalize_or_zero();
        let spread = if towards == Vec3::ZERO { PI } else { self.spread.clamp(0.0, PI) };
        if flat {
            let middle = towards.y.atan2(towards.x);
            return Vec2::from_angle(middle + rng.range_f32(-spread, spread)).extend(0.0);
        }
        // Evenly over the part of a ball that is allowed.
        let up = rng.range_f32(spread.cos(), 1.0);
        let around = Vec2::from_angle(rng.range_f32(0.0, TAU)) * (1.0 - up * up).max(0.0).sqrt();
        let towards = if towards == Vec3::ZERO { Vec3::Z } else { towards };
        Quat::from_rotation_arc(Vec3::Z, towards) * around.extend(up)
    }

    fn particle(&self, at: Vec3, rng: &mut Rng, flat: bool) -> (Particle, Transform) {
        let velocity = self.way(rng, flat) * self.speed * rng.range_f32(0.3, 1.0);
        let size = self.size * rng.range_f32(0.6, 1.0);
        let life = self.lasting * rng.range_f32(0.5, 1.0);
        let place = Transform::from_translation(at).with_scale(Vec3::splat(size));
        (Particle { velocity, falling: self.falling, size, age: 0.0, life }, place)
    }
}

pub(super) fn plugin(app: &mut App) {
    app.insert_resource(Dice(Rng::new(0))).add_systems(Update, fly);
    #[cfg(feature = "3d")]
    app.init_resource::<Balls>();
}

/// Only for looks, so it isn't the game's own.
#[derive(Resource)]
struct Dice(Rng);

#[derive(Component)]
pub(super) struct Particle {
    velocity: Vec3,
    falling: Vec3,
    size: f32,
    age: f32,
    life: f32,
}

/// What 3D particles are made of. Those with the same colour share it, so
/// that the graphics card draws them all at once.
#[cfg(feature = "3d")]
#[derive(Resource, Default)]
struct Balls {
    mesh: Option<Handle<Mesh>>,
    materials: HashMap<[u32; 4], Handle<StandardMaterial>>,
}

/// How many colours to remember. A game that makes them up as it goes would
/// otherwise fill the memory.
#[cfg(feature = "3d")]
const COLORS: usize = 64;

#[derive(SystemParam)]
pub(super) struct Bursts<'w, 's> {
    commands: Commands<'w, 's>,
    dice: ResMut<'w, Dice>,
    flying: Query<'w, 's, (), With<Particle>>,
    cameras: Query<'w, 's, &'static Projection, With<MainCamera>>,
    #[cfg(feature = "3d")]
    balls: ResMut<'w, Balls>,
    #[cfg(feature = "3d")]
    meshes: ResMut<'w, Assets<Mesh>>,
    #[cfg(feature = "3d")]
    materials: ResMut<'w, Assets<StandardMaterial>>,
}

impl Bursts<'_, '_> {
    pub fn throw(&mut self, at: Vec3, burst: &Burst) {
        let Some(lens) = self.cameras.iter().next() else { return };
        // Both renderers can be there, and a 3D camera can be a flat one too.
        let flat = cfg!(feature = "2d") && (!cfg!(feature = "3d") || matches!(lens, Projection::Orthographic(_)));
        if !(burst.lasting > 0.0 && burst.size > 0.0) || !at.is_finite() {
            return;
        }
        let count = (burst.count as usize).min(MOST.saturating_sub(self.flying.iter().len()));
        let rng = &mut self.dice.0;
        let mut particles: Vec<_> = (0..count).map(|_| burst.particle(at, rng, flat)).collect();
        #[cfg(feature = "2d")]
        if flat {
            let particles = std::mem::take(&mut particles);
            let square = Sprite::from_color(burst.color, Vec2::ONE);
            self.commands.spawn_batch(particles.into_iter().map(move |p| (p, square.clone())));
        }
        #[cfg(feature = "3d")]
        if !flat {
            let particles = std::mem::take(&mut particles);
            let mesh = self.balls.mesh.get_or_insert_with(|| self.meshes.add(Sphere::new(0.5).mesh().ico(1).unwrap()));
            let mesh = Mesh3d(mesh.clone());
            if self.balls.materials.len() >= COLORS {
                self.balls.materials.clear();
            }
            let key = burst.color.to_linear().to_f32_array().map(f32::to_bits);
            let material = self.balls.materials.entry(key).or_insert_with(|| {
                self.materials.add(StandardMaterial { base_color: burst.color, unlit: true, ..default() })
            });
            let material = MeshMaterial3d(material.clone());
            self.commands.spawn_batch(
                particles.into_iter().map(move |p| {
                    (p, mesh.clone(), material.clone(), NotShadowCaster, NotShadowReceiver, NotRayTraced)
                }),
            );
        }
    }
}

fn fly(time: Res<Time>, mut particles: Query<(Entity, &mut Particle, &mut Transform)>, mut commands: Commands) {
    let dt = time.delta_secs();
    if dt <= 0.0 {
        return;
    }
    for (entity, mut p, mut place) in &mut particles {
        p.age += dt;
        if p.age >= p.life {
            commands.entity(entity).despawn();
            continue;
        }
        let pull = p.falling * dt;
        p.velocity += pull;
        place.translation += p.velocity * dt;
        let left = 1.0 - p.age / p.life;
        place.scale = Vec3::splat(p.size * left);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn particles_go_where_they_should() {
        let mut rng = Rng::new(1);
        let all = Burst::new(Color::WHITE, 1, 1.0, 1.0);
        let right = all.clone().towards(Vec3::X * 5.0, 0.5);
        for flat in [true, false] {
            let mut middle = Vec3::ZERO;
            for _ in 0..1000 {
                let way = all.way(&mut rng, flat);
                middle += way / 1000.0;
                assert!((way.length() - 1.0).abs() < 1e-3 && (!flat || way.z == 0.0), "{way}");
                let way = right.way(&mut rng, flat);
                assert!(way.angle_between(Vec3::X) < 0.501, "{way}");
            }
            assert!(middle.length() < 0.1, "all ways are as likely: {middle}");
        }
    }

    #[test]
    fn particles_shrink_and_are_gone_in_time() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins).add_systems(Update, fly);
        let step = std::time::Duration::from_millis(100);
        app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(step));
        let mut rng = Rng::new(1);
        let burst = Burst::new(Color::WHITE, 20, 1.0, 1.0).lasting(1.0);
        for _ in 0..20 {
            app.world_mut().spawn(burst.particle(Vec3::ZERO, &mut rng, false));
        }
        let sizes = |app: &mut App| {
            let world = app.world_mut();
            world.query_filtered::<&Transform, With<Particle>>().iter(world).map(|t| t.scale.x).sum::<f32>()
        };
        let before = sizes(&mut app);
        (0..3).for_each(|_| app.update());
        assert!((0.1..before).contains(&sizes(&mut app)));
        (0..10).for_each(|_| app.update());
        assert_eq!(sizes(&mut app), 0.0);
    }
}
