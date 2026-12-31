//! What a scene tells the library about itself, and a camera for 2D games.

use bevy::prelude::*;

pub(crate) struct ScenePlugin;

impl Plugin for ScenePlugin {
    fn build(&self, app: &mut App) {
        #[cfg(feature = "3d")]
        app.init_resource::<SceneLook>();
        #[cfg(feature = "2d")]
        app.add_systems(PostUpdate, camera_2d::drive.before(TransformSystems::Propagate));
        let _ = app;
    }
}

/// Put this on the camera that shows the game. The graphics settings apply to
/// every camera that has it, whenever it is spawned.
#[derive(Component, Default, Clone, Copy, Debug)]
pub struct MainCamera;

/// Put this on the sun, or whichever directional light casts the shadows.
/// The shadow settings apply to it.
#[cfg(feature = "3d")]
#[derive(Component, Default, Clone, Copy, Debug)]
pub struct KeyLight;

/// Put this on a `PointLight` or `SpotLight` that should cast shadows. A lamp
/// with shadows costs a lot, a point light most of all, so the player's shadow
/// setting says how many do at once: those that are closest to the camera,
/// compared to how far they reach. The others shine without shadows, also
/// through walls. In a building, keep their `range` short, and describe its
/// rooms with [`Areas`](crate::areas::Areas): that turns off, through their
/// `Visibility`, the lamps whose light nobody can see.
///
/// The settings turn its shadows on and off, and its light shafts, which need
/// [`SceneLook::haze`] or a `FogVolume` of the game's own.
#[cfg(feature = "3d")]
#[derive(Component, Default, Clone, Copy, Debug)]
pub struct Lamp;

/// How far away the camera is looking, for depth of field. Put it on a
/// [`MainCamera`] and update it as the view changes; without it the focus
/// stays 10 metres away.
#[cfg(feature = "3d")]
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct FocusDistance(pub f32);

/// The numbers that depend on the scene rather than on the player's
/// settings. Change it when the scene changes.
#[cfg(feature = "3d")]
#[derive(Resource, Clone, Debug)]
pub struct SceneLook {
    /// Fog in the distance, if the scene has any. The player can turn it off.
    pub fog: Option<DistanceFog>,
    /// How far from the camera shadows are drawn, in metres. A shorter
    /// distance makes them sharper.
    pub shadow_distance: f32,
    /// The haze that light shafts show up in, if the scene has any.
    pub haze: Option<Haze>,
    /// The light from the sky while rays are traced. That ignores Bevy's
    /// ambient light. A camera with its own `EnvironmentMapLight` keeps that.
    pub sky: SkyLight,
}

/// Light from all around. See [`SceneLook::sky`].
#[cfg(feature = "3d")]
#[derive(Clone, Debug)]
pub struct SkyLight {
    /// Its colour straight up.
    pub above: Color,
    /// Its colour at the horizon.
    pub horizon: Color,
    /// The colour of what is below.
    pub below: Color,
    /// How bright it is, in candela per square metre.
    pub brightness: f32,
}

/// Put this on meshes that rays should go through while they are traced: far
/// scenery, or a glass dome around the scene.
#[cfg(feature = "3d")]
#[derive(Component, Default, Clone, Copy, Debug)]
pub struct NotRayTraced;

/// A box of haze. See [`SceneLook::haze`].
#[cfg(feature = "3d")]
#[derive(Clone, Debug)]
pub struct Haze {
    /// The middle of the box.
    pub center: Vec3,
    /// Its size along each axis, in metres.
    pub size: Vec3,
    /// The colour it scatters.
    pub color: Color,
    /// How thick it is. Around 0.02 suits an outdoor scene.
    pub density: f32,
}

#[cfg(feature = "3d")]
impl Default for SceneLook {
    fn default() -> Self {
        Self {
            fog: None,
            shadow_distance: 70.0,
            haze: Some(Haze {
                center: Vec3::Y * 8.0,
                size: Vec3::new(90.0, 16.0, 90.0),
                color: Color::WHITE,
                density: 0.02,
            }),
            sky: SkyLight {
                above: Color::srgb(0.75, 0.85, 1.0),
                horizon: Color::srgb(0.9, 0.92, 0.95),
                below: Color::srgb(0.45, 0.43, 0.4),
                brightness: 350.0,
            },
        }
    }
}

#[cfg(feature = "2d")]
pub use camera_2d::Camera2dRig;

#[cfg(feature = "2d")]
mod camera_2d {
    use bevy::camera::ScalingMode;
    use bevy::prelude::*;

    /// A 2D camera that shows at least a fixed area of the world, whatever
    /// the window's shape, and can follow something.
    ///
    /// ```no_run
    /// # use soapbox::prelude::*;
    /// # fn spawn(mut commands: Commands, player: Entity) {
    /// commands.spawn((MainCamera, Camera2dRig { follow: Some(player), ..Camera2dRig::new(800.0, 450.0) }));
    /// # }
    /// ```
    #[derive(Component, Clone, Debug)]
    #[require(Camera2d)]
    pub struct Camera2dRig {
        /// The area that is always visible at zoom 1. A window of another
        /// shape shows more on two sides, and never less.
        pub view: Vec2,
        /// 2 shows half as much, twice as large.
        pub zoom: f32,
        /// What to keep in the middle.
        pub follow: Option<Entity>,
        /// How many seconds it takes to close most of the distance to what it
        /// follows. 0 sticks to it.
        pub lag: f32,
        /// Edges of the world the view shouldn't go past. A world smaller
        /// than the view is centred.
        pub bounds: Option<Rect>,
    }

    impl Camera2dRig {
        /// Always show at least this much of the world.
        pub fn new(width: f32, height: f32) -> Self {
            Self { view: Vec2::new(width, height), zoom: 1.0, follow: None, lag: 0.15, bounds: None }
        }
    }

    /// The nearest place the camera can be without seeing past `bounds`.
    fn keep_inside(at: Vec2, half_view: Vec2, bounds: Rect) -> Vec2 {
        let room = (bounds.half_size() - half_view).max(Vec2::ZERO);
        at.clamp(bounds.center() - room, bounds.center() + room)
    }

    pub(super) fn drive(
        time: Res<Time>,
        mut cameras: Query<(&Camera2dRig, &Camera, &mut Transform, &mut Projection)>,
        targets: Query<&Transform, Without<Camera2dRig>>,
    ) {
        for (rig, camera, mut place, mut projection) in &mut cameras {
            let zoom = if rig.zoom > 0.0 { rig.zoom } else { 1.0 };
            let view = rig.view / zoom;
            if let Projection::Orthographic(lens) = &*projection {
                let fits = matches!(lens.scaling_mode, ScalingMode::AutoMin { min_width, min_height } if min_width == view.x && min_height == view.y);
                if !fits && let Projection::Orthographic(lens) = &mut *projection {
                    lens.scaling_mode = ScalingMode::AutoMin { min_width: view.x, min_height: view.y };
                }
            }
            let mut at = place.translation.xy();
            if let Some(target) = rig.follow.and_then(|e| targets.get(e).ok()) {
                let share = if rig.lag > 0.0 { 1.0 - (-time.delta_secs() * 3.0 / rig.lag).exp() } else { 1.0 };
                at = at.lerp(target.translation.xy(), share);
            }
            if let Some(bounds) = rig.bounds {
                let shape = camera.logical_viewport_size().map_or(1.0, |s| s.x / s.y.max(1.0));
                // The same rule as `AutoMin`: the shorter side fits exactly.
                let seen = if shape > view.x / view.y {
                    Vec2::new(view.y * shape, view.y)
                } else {
                    Vec2::new(view.x, view.x / shape)
                };
                at = keep_inside(at, seen / 2.0, bounds);
            }
            if at != place.translation.xy() {
                place.translation = at.extend(place.translation.z);
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn the_view_stays_inside_the_world() {
            let world = Rect::new(-100.0, -50.0, 100.0, 50.0);
            let half = Vec2::new(40.0, 20.0);
            assert_eq!(keep_inside(Vec2::new(90.0, 0.0), half, world), Vec2::new(60.0, 0.0));
            assert_eq!(keep_inside(Vec2::new(0.0, -99.0), half, world), Vec2::new(0.0, -30.0));
            // Smaller than the view: in the middle.
            assert_eq!(keep_inside(Vec2::new(90.0, 9.0), Vec2::splat(500.0), world), Vec2::ZERO);
        }
    }
}
