//! Moves the picture without moving the camera.

use bevy::camera::visibility::VisibilitySystems;
use bevy::prelude::*;

use super::{FeelSettings, share};
use crate::scene::MainCamera;

/// How many seconds it takes the strongest shake to stop.
const LASTS: f32 = 0.7;
/// The furthest that a 2D picture moves, as a share of its height.
const FURTHEST: f32 = 0.03;
/// The most that it turns, in radians.
const MOST_ROLL_2D: f32 = 0.02;
/// The most that a 3D camera turns up, sideways and around, in radians. It
/// doesn't move, or it could go through a wall.
const MOST_TURN: Vec3 = Vec3::new(0.035, 0.035, 0.05);

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<Shake>().add_systems(
        PostUpdate,
        (
            settle.before(TransformSystems::Propagate),
            shake.after(TransformSystems::Propagate).before(VisibilitySystems::UpdateFrusta),
        ),
    );
}

#[derive(Resource, Default)]
pub(super) struct Shake {
    /// From 0 to 1. What is seen is the square of it, so that it starts hard
    /// and ends softly.
    strength: f32,
    /// Whether the picture isn't where the camera is.
    moved: bool,
}

impl Shake {
    pub fn add(&mut self, strength: f32) {
        self.strength = (self.strength + strength).min(1.0);
    }
}

/// Weaker every frame. Bevy only works out where the camera is when its
/// `Transform` changes, so say that it did, or each shake would come on top of
/// the last.
fn settle(time: Res<Time>, mut shake: ResMut<Shake>, mut cameras: Query<&mut Transform, With<MainCamera>>) {
    if shake.strength <= 0.0 && !shake.moved {
        return;
    }
    shake.strength = (shake.strength - time.delta_secs() / LASTS).max(0.0);
    shake.moved = false;
    for mut camera in &mut cameras {
        camera.set_changed();
    }
}

fn shake(
    time: Res<Time>,
    settings: Res<FeelSettings>,
    mut shake: ResMut<Shake>,
    mut cameras: Query<(&mut GlobalTransform, &Projection), With<MainCamera>>,
) {
    let much = shake.strength.powi(2) * share(settings.shake);
    if much <= 0.0 {
        return;
    }
    shake.moved = true;
    let wave = waves(time.elapsed_secs_wrapped()) * much;
    for (mut camera, lens) in &mut cameras {
        let by = match lens {
            Projection::Orthographic(lens) => {
                let far = lens.area.height() * FURTHEST;
                Transform::from_xyz(wave.x * far, wave.y * far, 0.0)
                    .with_rotation(Quat::from_rotation_z(wave.z * MOST_ROLL_2D))
            }
            _ => {
                let turn = wave * MOST_TURN;
                Transform::from_rotation(Quat::from_euler(EulerRot::YXZ, turn.y, turn.x, turn.z))
            }
        };
        *camera = camera.mul_transform(by);
    }
}

/// Three numbers between -1 and 1 that go back and forth without a pattern
/// that anyone would notice. They are smooth, so the speed of the game's
/// frames doesn't change how a shake looks.
fn waves(t: f32) -> Vec3 {
    let wave = |a: f32, b: f32, from: f32| 0.6 * (t * a + from).sin() + 0.4 * (t * b + from * 2.0).sin();
    Vec3::new(wave(71.0, 113.0, 0.0), wave(83.0, 97.0, 2.0), wave(61.0, 107.0, 4.0))
}

#[cfg(test)]
mod tests {
    use bevy::time::TimeUpdateStrategy;

    use super::*;

    /// The camera, after this many frames of a sixtieth of a second.
    fn frames(app: &mut App, frames: u32) -> (Transform, GlobalTransform) {
        for _ in 0..frames {
            app.update();
        }
        let mut camera = app.world_mut().query_filtered::<(&Transform, &GlobalTransform), With<MainCamera>>();
        camera.single(app.world()).map(|(t, g)| (*t, *g)).unwrap()
    }

    fn app(lens: Projection) -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, TransformPlugin, plugin)).init_resource::<FeelSettings>();
        app.insert_resource(TimeUpdateStrategy::ManualDuration(std::time::Duration::from_micros(16_667)));
        app.world_mut().spawn((MainCamera, lens, Transform::from_xyz(3.0, 4.0, 5.0)));
        app.update();
        app
    }

    #[test]
    fn the_picture_shakes_and_ends_where_it_was() {
        let flat = OrthographicProjection {
            area: Rect::new(-160.0, -90.0, 160.0, 90.0),
            ..OrthographicProjection::default_2d()
        };
        for lens in [Projection::Orthographic(flat), Projection::Perspective(default())] {
            let mut app = app(lens);
            let still = frames(&mut app, 1);
            app.world_mut().resource_mut::<Shake>().add(1.0);
            let mut most = 0.0f32;
            for _ in 0..40 {
                let (camera, seen) = frames(&mut app, 1);
                assert_eq!(camera, still.0, "the camera itself stays");
                let off = seen.reparented_to(&still.1);
                assert!(off.translation.length() < 180.0 * FURTHEST * 1.5, "each frame starts over: {off:?}");
                most = most.max(off.translation.length() + off.rotation.to_axis_angle().1.abs());
            }
            assert!(most > 0.02, "it hardly moved: {most}");
            assert_eq!(frames(&mut app, 10), still);
        }
    }

    #[test]
    fn players_can_turn_it_off() {
        let mut app = app(Projection::Perspective(default()));
        app.world_mut().resource_mut::<FeelSettings>().shake = 0.0;
        app.world_mut().resource_mut::<Shake>().add(1.0);
        let (camera, seen) = frames(&mut app, 5);
        assert_eq!(GlobalTransform::from(camera), seen);
    }
}
