//! Graphics settings: what the player can change, and how each choice maps
//! onto Bevy's renderer.
//!
//! [`GraphicsSettings`] is what counts. The settings page edits it, and the
//! systems here copy it onto every [`MainCamera`] and [`KeyLight`], when it
//! changes and when a new one appears. What depends on the scene instead of
//! the player is in [`SceneLook`].
//!
//! [`KeyLight`]: crate::scene::KeyLight
//! [`SceneLook`]: crate::scene::SceneLook

#[cfg(any(feature = "2d", feature = "3d"))]
mod apply;
mod fps;
#[cfg(feature = "3d")]
mod lod;
#[cfg(feature = "3d")]
mod mips;
#[cfg(feature = "ray-tracing")]
mod ray_tracing;
mod rows;
#[cfg(feature = "upscaling")]
mod upscaling;

use bevy::prelude::*;
use bevy::settings::{ReflectSettingsGroup, SettingsGroup};

#[cfg(feature = "3d")]
pub use lod::Lod;

#[cfg(any(feature = "2d", feature = "3d"))]
use crate::scene::MainCamera;

/// Anti-aliasing: how jagged edges are smoothed.
#[derive(Reflect, Default, Clone, Copy, PartialEq, Eq, Debug)]
pub enum AntiAliasing {
    /// Not at all.
    Off,
    /// Fast, and blurs a little.
    Fxaa,
    /// Sharper than FXAA, and still cheap.
    Smaa,
    /// Sharp edges, four samples per pixel.
    #[cfg_attr(not(feature = "3d"), default)]
    Msaa4,
    /// The smoothest, using earlier frames. 3D cameras only; others use SMAA.
    #[cfg_attr(feature = "3d", default)]
    Taa,
}

/// A quality from off to ultra.
#[derive(Reflect, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
#[allow(missing_docs)]
pub enum Level {
    Off,
    Low,
    Medium,
    #[default]
    High,
    Ultra,
}

/// The glow around bright things.
#[derive(Reflect, Default, Clone, Copy, PartialEq, Eq, Debug)]
#[allow(missing_docs)]
pub enum BloomLevel {
    Off,
    #[default]
    Subtle,
    Strong,
}

/// Blur on whatever the camera isn't focused on.
#[derive(Reflect, Default, Clone, Copy, PartialEq, Eq, Debug)]
pub enum DofMode {
    /// None.
    #[default]
    Off,
    /// A plain blur.
    Gaussian,
    /// A blur shaped like a camera lens. Costs more.
    Bokeh,
}

/// Drawing at a lower resolution and rebuilding the picture with FSR.
#[derive(Reflect, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Upscaling {
    /// Drawing at the window's resolution.
    #[default]
    Off,
    /// Two thirds of the width and height.
    Quality,
    /// A little less than that.
    Balanced,
    /// Half the width and height.
    Performance,
}

/// How soon models switch to their simpler meshes; see [`Lod`].
#[derive(Reflect, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Detail {
    /// Simple meshes everywhere.
    Low,
    /// Detailed only when close.
    Medium,
    /// Detailed at a normal distance.
    #[default]
    High,
    /// Detailed at any distance.
    Ultra,
}

/// Every graphics option, saved to the `[graphics]` section of the settings
/// file. The file can be edited by hand, so numbers are clamped when used.
#[derive(Resource, SettingsGroup, Reflect, Clone, PartialEq, Debug)]
#[reflect(Resource, SettingsGroup, Default)]
#[settings_group(group = "graphics")]
#[allow(missing_docs)]
pub struct GraphicsSettings {
    /// Exposure offset in camera stops.
    pub brightness: f32,
    pub show_fps: bool,
    pub anti_aliasing: AntiAliasing,
    pub sharpening: bool,
    pub shadows: Level,
    pub contact_shadows: bool,
    pub ambient_occlusion: Level,
    /// Only does something with the feature `ray-tracing`, on a graphics card that can.
    pub ray_tracing: bool,
    /// Only does something with the feature `upscaling`, on a graphics card
    /// that can, for 3D cameras with perspective that fill the window. The
    /// presets leave it alone.
    pub upscaling: Upscaling,
    pub model_detail: Detail,
    pub bloom: BloomLevel,
    pub light_shafts: bool,
    pub depth_of_field: DofMode,
    pub motion_blur: bool,
    pub lens_effects: bool,
    pub fog: bool,
}

impl Default for GraphicsSettings {
    fn default() -> Self {
        let mut settings = Self {
            brightness: 0.0,
            show_fps: false,
            anti_aliasing: AntiAliasing::default(),
            sharpening: true,
            shadows: Level::High,
            contact_shadows: true,
            ambient_occlusion: Level::Medium,
            ray_tracing: false,
            upscaling: Upscaling::Off,
            model_detail: Detail::High,
            bloom: BloomLevel::Subtle,
            light_shafts: false,
            depth_of_field: DofMode::Off,
            motion_blur: false,
            lens_effects: false,
            fog: true,
        };
        settings.fit_browser();
        settings
    }
}

/// Whether this draws with WebGL, which can't read the scene's depth. Most
/// effects need that, and asking for one anyway stops the game.
const WEBGL: bool = cfg!(target_family = "wasm");

const BRIGHTNESS: std::ops::RangeInclusive<f32> = -1.5..=1.5;

impl GraphicsSettings {
    /// In a browser, turn off what WebGL can't do.
    fn fit_browser(&mut self) {
        if !WEBGL {
            return;
        }
        if self.anti_aliasing == AntiAliasing::Taa {
            self.anti_aliasing = AntiAliasing::Smaa;
        }
        self.ambient_occlusion = Level::Off;
        self.depth_of_field = DofMode::Off;
        self.upscaling = Upscaling::Off;
        (self.sharpening, self.contact_shadows, self.light_shafts, self.motion_blur) = (false, false, false, false);
    }

    #[cfg(any(feature = "2d", feature = "3d"))]
    fn brightness(&self) -> f32 {
        if self.brightness.is_finite() { self.brightness.clamp(*BRIGHTNESS.start(), *BRIGHTNESS.end()) } else { 0.0 }
    }

    /// Whether light is traced: the player wants it and the graphics card can.
    #[cfg(any(feature = "2d", feature = "3d"))]
    pub fn ray_tracing_active(&self) -> bool {
        #[cfg(feature = "ray-tracing")]
        return self.ray_tracing && ray_tracing::supported();
        #[cfg(not(feature = "ray-tracing"))]
        false
    }

    /// Whether the picture is upscaled: the player wants it, the graphics card
    /// can, and no rays are traced.
    #[cfg(any(feature = "2d", feature = "3d"))]
    pub fn upscaling_active(&self) -> bool {
        #[cfg(feature = "upscaling")]
        return self.upscaling != Upscaling::Off && upscaling::supported() && !self.ray_tracing_active();
        #[cfg(not(feature = "upscaling"))]
        false
    }

    /// Ray tracing can't be combined with MSAA. Upscaling smooths edges itself.
    #[cfg(any(feature = "2d", feature = "3d"))]
    fn anti_aliasing_active(&self, is_3d: bool) -> AntiAliasing {
        match self.anti_aliasing {
            _ if is_3d && self.upscaling_active() => AntiAliasing::Off,
            AntiAliasing::Msaa4 if is_3d && self.ray_tracing_active() => AntiAliasing::Taa,
            AntiAliasing::Taa if !is_3d => AntiAliasing::Smaa,
            as_chosen => as_chosen,
        }
    }

    /// Ambient occlusion can't be combined with MSAA. Rays find the real one.
    #[cfg(feature = "3d")]
    fn ambient_occlusion_active(&self) -> bool {
        self.ambient_occlusion != Level::Off
            && self.anti_aliasing_active(true) != AntiAliasing::Msaa4
            && !self.ray_tracing_active()
    }

    /// With ray tracing, only light shafts still need shadow maps.
    #[cfg(feature = "3d")]
    fn shadow_maps_active(&self) -> bool {
        self.shadows != Level::Off && (!self.ray_tracing_active() || self.light_shafts)
    }

    // The next four look up the scene's depth or movement for each pixel of the
    // finished picture, and upscaling has them for fewer.

    #[cfg(feature = "3d")]
    fn light_shafts_active(&self) -> bool {
        self.light_shafts && !self.upscaling_active()
    }

    #[cfg(feature = "3d")]
    fn depth_of_field_active(&self) -> DofMode {
        if self.upscaling_active() { DofMode::Off } else { self.depth_of_field }
    }

    #[cfg(feature = "3d")]
    fn motion_blur_active(&self) -> bool {
        self.motion_blur && !self.upscaling_active()
    }

    #[cfg(feature = "3d")]
    fn contact_shadows_active(&self) -> bool {
        self.contact_shadows && self.shadows != Level::Off && !self.ray_tracing_active() && !self.upscaling_active()
    }
}

/// Quality presets. They set what costs performance and leave what is a
/// matter of taste alone.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[allow(missing_docs)]
pub enum Preset {
    Low,
    Medium,
    High,
    Ultra,
}

impl Preset {
    /// Cheapest first.
    pub const ALL: [Preset; 4] = [Preset::Low, Preset::Medium, Preset::High, Preset::Ultra];

    /// Set everything the preset covers.
    pub fn apply(self, s: &mut GraphicsSettings) {
        use AntiAliasing as A;
        type Values = (AntiAliasing, bool, Level, bool, Level, BloomLevel, bool, Detail);
        let v: Values = match self {
            Preset::Low => (A::Fxaa, false, Level::Low, false, Level::Off, BloomLevel::Off, false, Detail::Low),
            Preset::Medium => {
                (A::Smaa, false, Level::Medium, false, Level::Low, BloomLevel::Subtle, false, Detail::Medium)
            }
            Preset::High => (A::Taa, true, Level::High, true, Level::Medium, BloomLevel::Subtle, false, Detail::High),
            Preset::Ultra => (A::Taa, true, Level::Ultra, true, Level::High, BloomLevel::Subtle, true, Detail::Ultra),
        };
        (s.anti_aliasing, s.sharpening, s.shadows, s.contact_shadows) = (v.0, v.1, v.2, v.3);
        (s.ambient_occlusion, s.bloom, s.light_shafts, s.model_detail) = (v.4, v.5, v.6, v.7);
        s.fit_browser();
    }

    /// The preset these settings match, if any.
    pub fn detect(s: &GraphicsSettings) -> Option<Preset> {
        Self::ALL.into_iter().find(|p| {
            let mut with = s.clone();
            p.apply(&mut with);
            with == *s
        })
    }
}

/// A Steam Deck starts on Medium, which aims for a steady 60 frames per
/// second in a scene that suits High on a desktop.
pub(crate) fn first_run_defaults(app: &mut App) {
    if crate::client::on_steam_deck() && !app.world().contains_resource::<GraphicsSettings>() {
        let mut settings = GraphicsSettings::default();
        if cfg!(feature = "3d") {
            Preset::Medium.apply(&mut settings);
        }
        app.insert_resource(settings);
    }
}

pub(crate) struct GraphicsPlugin;

impl Plugin for GraphicsPlugin {
    fn build(&self, app: &mut App) {
        rows::add(app);
        app.add_plugins(fps::FpsPlugin);
        // Late, so that a camera or light spawned in `Update` is right in its first frame.
        #[cfg(any(feature = "2d", feature = "3d"))]
        app.add_systems(PostUpdate, apply::cameras);
        // The game may have set something itself.
        #[cfg(all(feature = "3d", target_family = "wasm"))]
        app.add_systems(
            PostUpdate,
            (|mut settings: ResMut<GraphicsSettings>| {
                let mut fitted = settings.clone();
                fitted.fit_browser();
                settings.set_if_neq(fitted);
            })
            .run_if(resource_changed::<GraphicsSettings>)
            .before(apply::cameras)
            .before(apply::lights),
        );
        #[cfg(feature = "3d")]
        app.add_systems(PostUpdate, (apply::lights, apply::follow_focus))
            .add_systems(
                PostUpdate,
                apply::lamps
                    .after(TransformSystems::Propagate)
                    .after(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate)
                    // Which looks for what throws shadows only where there are any.
                    .before(bevy::light::SimulationLightSystems::AssignLightsToClusters),
            )
            .add_systems(
                PostUpdate,
                crate::areas::lamps::light_up
                    .after(TransformSystems::Propagate)
                    .before(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate),
            )
            .add_systems(PostUpdate, mips::add_mips.after(bevy::asset::AssetEventSystems))
            .add_systems(PostUpdate, lod::choose_meshes.after(TransformSystems::Propagate));
        #[cfg(feature = "ray-tracing")]
        app.add_plugins(ray_tracing::RayTracingPlugin);
        #[cfg(feature = "upscaling")]
        app.add_plugins(upscaling::UpscalingPlugin);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(feature = "3d")]
    #[test]
    fn the_default_is_the_high_preset() {
        assert_eq!(Preset::detect(&GraphicsSettings::default()), Some(Preset::High));
    }

    #[test]
    fn presets_leave_taste_alone_and_any_change_makes_it_custom() {
        for preset in Preset::ALL {
            let mut s = GraphicsSettings { motion_blur: true, brightness: 0.5, ..default() };
            preset.apply(&mut s);
            assert!(s.motion_blur && s.brightness == 0.5);
            assert_eq!(Preset::detect(&s), Some(preset));
            s.contact_shadows = !s.contact_shadows;
            assert_eq!(Preset::detect(&s), None);
        }
    }
}
