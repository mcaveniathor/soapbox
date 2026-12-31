//! Copies the settings onto cameras and lights.

use bevy::anti_alias::contrast_adaptive_sharpening::ContrastAdaptiveSharpening;
use bevy::anti_alias::fxaa::Fxaa;
use bevy::anti_alias::smaa::{Smaa, SmaaPreset};
use bevy::camera::Hdr;
use bevy::post_process::bloom::Bloom;
use bevy::post_process::effect_stack::{ChromaticAberration, Vignette};
use bevy::prelude::*;
use bevy::render::view::{ColorGrading, ColorGradingGlobal, Msaa};

#[cfg(feature = "3d")]
pub(super) use three_d::{follow_focus, lamps, lights};

use super::{AntiAliasing, BloomLevel, GraphicsSettings, MainCamera};
#[cfg(feature = "3d")]
use crate::scene::{FocusDistance, SceneLook};

/// Every camera when a setting changed, and new cameras straight away.
pub(super) fn cameras(
    settings: Res<GraphicsSettings>,
    #[cfg(feature = "3d")] look: Res<SceneLook>,
    #[cfg(feature = "3d")] cameras_3d: Query<
        (Option<&FocusDistance>, Option<&Projection>, Option<&Camera>),
        With<Camera3d>,
    >,
    cameras: Query<(Entity, Ref<MainCamera>)>,
    mut commands: Commands,
) {
    let changed = settings.is_changed();
    #[cfg(feature = "3d")]
    let changed = changed || look.is_changed();
    for (camera, marker) in &cameras {
        if !(changed || marker.is_added()) {
            continue;
        }
        let mut e = commands.entity(camera);
        #[cfg(feature = "3d")]
        if let Ok((focus, lens, view)) = cameras_3d.get(camera) {
            let mut settings = settings.clone();
            let flat = matches!(lens, Some(Projection::Orthographic(_) | Projection::Custom(_)));
            if flat || view.is_some_and(|v| v.viewport.is_some()) {
                settings.upscaling = super::Upscaling::Off;
            }
            common(&mut e, &settings, true);
            three_d::camera(&mut e, &settings, &look, focus);
            continue;
        }
        common(&mut e, &settings, false);
    }
}

/// What 2D and 3D cameras share.
fn common(e: &mut EntityCommands, s: &GraphicsSettings, has_taa: bool) {
    e.insert(Hdr);

    use AntiAliasing as A;
    let aa = s.anti_aliasing_active(has_taa);
    e.insert(if aa == A::Msaa4 { Msaa::Sample4 } else { Msaa::Off });
    if aa == A::Fxaa {
        e.insert(Fxaa::default())
    } else {
        e.remove::<Fxaa>()
    };
    if aa == A::Smaa {
        e.insert(Smaa { preset: SmaaPreset::High })
    } else {
        e.remove::<Smaa>()
    };
    if has_taa && s.sharpening && aa != A::Off {
        e.insert(ContrastAdaptiveSharpening { enabled: true, sharpening_strength: 0.5, denoise: false });
    } else {
        e.remove::<ContrastAdaptiveSharpening>();
    }

    match s.bloom {
        BloomLevel::Off => e.remove::<Bloom>(),
        BloomLevel::Subtle => e.insert(Bloom { intensity: 0.08, ..Bloom::NATURAL }),
        BloomLevel::Strong => e.insert(Bloom::NATURAL),
    };

    if s.lens_effects {
        let fringe = ChromaticAberration { intensity: 0.012, ..default() };
        e.insert((Vignette { intensity: 0.35, ..default() }, fringe));
    } else {
        e.remove::<(Vignette, ChromaticAberration)>();
    }

    e.insert(ColorGrading { global: ColorGradingGlobal { exposure: s.brightness(), ..default() }, ..default() });
}

#[cfg(feature = "3d")]
mod three_d {
    use bevy::anti_alias::taa::TemporalAntiAliasing;
    use bevy::core_pipeline::prepass::{DepthPrepass, MotionVectorPrepass, NormalPrepass};
    use bevy::light::{
        CascadeShadowConfigBuilder, DirectionalLightShadowMap, FogVolume, PointLightShadowMap, ShadowFilteringMethod,
        VolumetricFog, VolumetricLight,
    };
    use bevy::pbr::{ContactShadows, ScreenSpaceAmbientOcclusion, ScreenSpaceAmbientOcclusionQualityLevel as Ssao};
    use bevy::post_process::dof::{DepthOfField, DepthOfFieldMode};
    use bevy::post_process::motion_blur::MotionBlur;
    use bevy::prelude::*;
    use bevy::render::camera::{MipBias, TemporalJitter};

    use super::super::{AntiAliasing, DofMode, GraphicsSettings, Level};
    use crate::scene::{FocusDistance, KeyLight, Lamp, MainCamera, SceneLook};

    pub fn camera(e: &mut EntityCommands, s: &GraphicsSettings, look: &SceneLook, focus: Option<&FocusDistance>) {
        let taa = s.anti_aliasing_active(true) == AntiAliasing::Taa;
        let upscaled = s.upscaling_active();
        #[cfg(feature = "upscaling")]
        super::super::upscaling::camera(e, s);
        if taa {
            e.insert(TemporalAntiAliasing::default());
        } else if upscaled {
            // It needs the jitter, too.
            e.remove::<TemporalAntiAliasing>();
        } else {
            // Its jitter would shake the image with nothing to resolve it.
            e.remove::<(TemporalAntiAliasing, TemporalJitter, MipBias)>();
        }

        // Temporal filtering only looks right with something to smooth it over time.
        e.insert(match s.shadows {
            Level::Low => ShadowFilteringMethod::Hardware2x2,
            Level::Ultra if taa || upscaled => ShadowFilteringMethod::Temporal,
            _ => ShadowFilteringMethod::Gaussian,
        });

        let ssao = s.ambient_occlusion_active();
        if ssao {
            let quality_level = match s.ambient_occlusion {
                Level::Off | Level::Low => Ssao::Low,
                Level::Medium => Ssao::Medium,
                Level::High => Ssao::High,
                Level::Ultra => Ssao::Ultra,
            };
            e.insert(ScreenSpaceAmbientOcclusion { quality_level, ..default() });
        } else {
            e.remove::<ScreenSpaceAmbientOcclusion>();
        }

        let contact = s.contact_shadows_active();
        if contact {
            e.insert(ContactShadows::default())
        } else {
            e.remove::<ContactShadows>()
        };

        let blur = s.depth_of_field_active();
        if blur == DofMode::Off {
            e.remove::<DepthOfField>();
        } else {
            let bokeh = blur == DofMode::Bokeh;
            e.insert(DepthOfField {
                mode: if bokeh { DepthOfFieldMode::Bokeh } else { DepthOfFieldMode::Gaussian },
                focal_distance: focus.map_or(10.0, |f| f.0),
                aperture_f_stops: 2.8,
                ..default()
            });
        }

        let motion_blur = s.motion_blur_active();
        if motion_blur {
            e.insert(MotionBlur::default())
        } else {
            e.remove::<MotionBlur>()
        };

        match &look.fog {
            Some(fog) if s.fog => e.insert(fog.clone()),
            _ => e.remove::<DistanceFog>(),
        };

        if s.light_shafts_active() && look.haze.is_some() {
            e.insert(VolumetricFog { ambient_intensity: 0.0, step_count: 48, jitter: 0.5, ..default() });
        } else {
            e.remove::<VolumetricFog>();
        }

        let traced = s.ray_tracing_active();
        #[cfg(feature = "ray-tracing")]
        ray_tracing(e, traced);

        // Each effect adds the prepasses it needs; drop the ones nothing needs any more.
        if !(ssao || contact || taa || motion_blur || traced || upscaled) {
            e.remove::<DepthPrepass>();
        }
        if !ssao {
            e.remove::<NormalPrepass>();
        }
        if !(taa || motion_blur || traced || upscaled) {
            e.remove::<MotionVectorPrepass>();
        }
    }

    #[cfg(feature = "ray-tracing")]
    fn ray_tracing(e: &mut EntityCommands, on: bool) {
        use bevy::camera::CameraMainTextureUsages;
        use bevy::core_pipeline::prepass::{DeferredPrepass, DeferredPrepassDoubleBuffer, DepthPrepassDoubleBuffer};
        use bevy::render::render_resource::TextureUsages;
        use bevy::solari::prelude::SolariLighting;

        if on {
            e.insert((
                // ReSTIR shares what rays find between pixels and frames. Without it there is
                // more grain than the denoiser can hide.
                SolariLighting { restir: true, ..default() },
                // It writes to the picture from a compute shader.
                CameraMainTextureUsages::default().with(TextureUsages::STORAGE_BINDING),
            ));
        } else {
            e.remove::<(SolariLighting, DeferredPrepass, DeferredPrepassDoubleBuffer, DepthPrepassDoubleBuffer)>();
            e.insert(CameraMainTextureUsages::default());
        }
    }

    /// Marks the haze that light shafts show up in.
    #[derive(Component)]
    pub struct HazeVolume;

    /// Shadows, and the haze for light shafts.
    pub fn lights(
        settings: Res<GraphicsSettings>,
        look: Res<SceneLook>,
        mut lights: Query<(Entity, &mut DirectionalLight, Ref<KeyLight>)>,
        volumes: Query<Entity, With<HazeVolume>>,
        mut shadow_map: ResMut<DirectionalLightShadowMap>,
        mut commands: Commands,
    ) {
        let s = &*settings;
        let changed = settings.is_changed() || look.is_changed();
        let (size, cascades) = match s.shadows {
            Level::Off | Level::Low => (512, 1),
            Level::Medium => (1024, 2),
            Level::High => (2048, 3),
            Level::Ultra => (4096, 4),
        };
        // WebGL has one.
        let cascades = if super::super::WEBGL { 1 } else { cascades };
        for (entity, mut light, marker) in &mut lights {
            if !(changed || marker.is_added()) {
                continue;
            }
            light.shadow_maps_enabled = s.shadow_maps_active();
            light.contact_shadows_enabled = s.contact_shadows_active();
            let far = if look.shadow_distance > 1.0 { look.shadow_distance } else { 1.0 };
            let config = CascadeShadowConfigBuilder {
                num_cascades: cascades,
                maximum_distance: far,
                first_cascade_far_bound: if cascades == 1 { far } else { far / 9.0 },
                ..default()
            };
            let mut e = commands.entity(entity);
            e.insert(config.build());
            if s.light_shafts_active() {
                e.insert(VolumetricLight)
            } else {
                e.remove::<VolumetricLight>()
            };
        }
        if !changed {
            return;
        }
        if shadow_map.size != size {
            shadow_map.size = size;
        }
        for volume in &volumes {
            commands.entity(volume).despawn();
        }
        if let Some(haze) = look.haze.as_ref().filter(|_| s.light_shafts_active()) {
            commands.spawn((
                FogVolume {
                    fog_color: haze.color,
                    density_factor: haze.density,
                    scattering_asymmetry: 0.7,
                    ..default()
                },
                Transform::from_translation(haze.center).with_scale(haze.size),
                HazeVolume,
            ));
        }
    }

    /// How many lamps cast shadows at once, and the size of a point light's shadow maps.
    /// One without a shadow shines through walls, so `High` has enough for what is
    /// around someone in the middle of a ship with its doors open.
    fn lamp_shadows(level: Level) -> (usize, usize) {
        match level {
            Level::Off => (0, 256),
            Level::Low => (2, 256),
            Level::Medium => (4, 512),
            Level::High => (12, 1024),
            Level::Ultra => (16, 2048),
        }
    }

    /// One that casts shadows already counts as this much closer, or two that
    /// are as far away would take turns.
    const KEEP: f32 = 0.85;

    /// Shadows and light shafts of the closest lamps.
    pub fn lamps(
        settings: Res<GraphicsSettings>,
        cameras: Query<&GlobalTransform, With<MainCamera>>,
        mut lamps: Query<
            (
                Entity,
                &GlobalTransform,
                Option<&mut PointLight>,
                Option<&mut SpotLight>,
                Has<VolumetricLight>,
                &InheritedVisibility,
            ),
            With<Lamp>,
        >,
        mut shadow_map: ResMut<PointLightShadowMap>,
        mut order: Local<Vec<(f32, Entity)>>,
        mut commands: Commands,
    ) {
        let s = &*settings;
        let (most, size) = lamp_shadows(s.shadows);
        let most = if s.shadow_maps_active() { most } else { 0 };
        if shadow_map.size != size {
            shadow_map.size = size;
        }
        order.clear();
        for (entity, at, point, spot, _, visible) in &lamps {
            let (intensity, range, casts) = match (point, spot) {
                (Some(l), _) => (l.intensity, l.range, l.shadow_maps_enabled),
                (_, Some(l)) => (l.intensity, l.range, l.shadow_maps_enabled),
                _ => continue,
            };
            // What is off needs no shadows.
            if intensity <= 0.0 || range <= 0.0 || !visible.get() {
                continue;
            }
            let distance = |camera: &GlobalTransform| camera.translation().distance(at.translation());
            let distance = cameras.iter().map(distance).fold(f32::INFINITY, f32::min) / range;
            order.push((if casts { distance * KEEP } else { distance }, entity));
        }
        order.sort_by(|a, b| a.0.total_cmp(&b.0));
        order.truncate(most);
        for (entity, _, point, spot, shafts, _) in &mut lamps {
            let casts = order.iter().any(|(_, e)| *e == entity);
            let contact = casts && s.contact_shadows_active();
            if let Some(mut light) = point
                && (light.shadow_maps_enabled, light.contact_shadows_enabled) != (casts, contact)
            {
                (light.shadow_maps_enabled, light.contact_shadows_enabled) = (casts, contact);
            }
            if let Some(mut light) = spot
                && (light.shadow_maps_enabled, light.contact_shadows_enabled) != (casts, contact)
            {
                (light.shadow_maps_enabled, light.contact_shadows_enabled) = (casts, contact);
            }
            // Without shadows there is nothing to make shafts of.
            if shafts != (casts && s.light_shafts) {
                if shafts {
                    commands.entity(entity).remove::<VolumetricLight>();
                } else {
                    commands.entity(entity).insert(VolumetricLight);
                }
            }
        }
    }

    pub fn follow_focus(mut cameras: Query<(&FocusDistance, &mut DepthOfField)>) {
        for (focus, mut blur) in &mut cameras {
            if (blur.focal_distance - focus.0).abs() > 0.01 {
                blur.focal_distance = focus.0;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> App {
        let mut app = App::new();
        app.init_resource::<GraphicsSettings>().add_systems(PostUpdate, cameras);
        #[cfg(feature = "3d")]
        app.init_resource::<SceneLook>();
        app
    }

    #[test]
    fn a_camera_spawned_later_gets_every_option() {
        let mut app = app();
        app.insert_resource(GraphicsSettings { lens_effects: true, anti_aliasing: AntiAliasing::Fxaa, ..default() });
        app.update();
        app.update();
        let camera = app.world_mut().spawn(MainCamera).id();
        app.update();
        let camera = app.world().entity(camera);
        assert!(camera.contains::<Bloom>() && camera.contains::<Vignette>() && camera.contains::<Fxaa>());
    }

    #[test]
    fn options_come_off_again_on_every_camera() {
        let mut app = app();
        let cameras = [app.world_mut().spawn(MainCamera).id(), app.world_mut().spawn(MainCamera).id()];
        app.update();
        app.world_mut().resource_mut::<GraphicsSettings>().bloom = BloomLevel::Off;
        app.update();
        for camera in cameras {
            assert!(!app.world().entity(camera).contains::<Bloom>());
        }
    }

    #[cfg(feature = "upscaling")]
    #[test]
    fn upscaling_takes_the_place_of_anti_aliasing_and_gives_it_back() {
        use bevy::anti_alias::taa::TemporalAntiAliasing;
        use bevy::post_process::motion_blur::MotionBlur;
        use bevy::render::camera::{MipBias, TemporalJitter};
        use bevy_framegen::Upscaling as Fsr;

        super::super::upscaling::pretend_supported();
        let mut app = app();
        app.insert_resource(GraphicsSettings { motion_blur: true, ..default() });
        let camera = app.world_mut().spawn((MainCamera, Camera3d::default())).id();
        // Upscaling can't do a part of the window, or a view without perspective.
        let half = Camera { viewport: Some(default()), ..default() };
        let part = app.world_mut().spawn((MainCamera, Camera3d::default(), half)).id();
        let flat = Projection::Orthographic(OrthographicProjection::default_3d());
        let flat = app.world_mut().spawn((MainCamera, Camera3d::default(), flat)).id();
        app.update();
        let bias = app.world().get::<MipBias>(camera).unwrap().0;

        app.world_mut().resource_mut::<GraphicsSettings>().upscaling = super::super::Upscaling::Quality;
        app.update();
        let e = app.world().entity(camera);
        assert!(e.contains::<Fsr>() && e.contains::<TemporalJitter>());
        assert!(!e.contains::<TemporalAntiAliasing>() && !e.contains::<MotionBlur>());
        assert_eq!(*e.get::<Msaa>().unwrap(), Msaa::Off);
        for other in [part, flat] {
            let e = app.world().entity(other);
            assert!(!e.contains::<Fsr>() && e.contains::<TemporalAntiAliasing>());
        }

        app.world_mut().resource_mut::<GraphicsSettings>().upscaling = super::super::Upscaling::Off;
        app.update();
        let e = app.world().entity(camera);
        assert!(!e.contains::<Fsr>() && e.contains::<TemporalAntiAliasing>() && e.contains::<MotionBlur>());
        assert_eq!(e.get::<MipBias>().unwrap().0, bias);
    }

    #[cfg(feature = "2d")]
    #[test]
    fn a_2d_camera_gets_no_taa() {
        let mut app = app();
        app.insert_resource(GraphicsSettings { anti_aliasing: AntiAliasing::Taa, ..default() });
        let camera = app.world_mut().spawn((MainCamera, Camera2d)).id();
        app.update();
        assert!(app.world().entity(camera).contains::<Smaa>());
    }

    #[cfg(feature = "3d")]
    #[test]
    fn only_the_closest_lamps_cast_shadows() {
        use super::super::Level;
        use crate::scene::Lamp;
        use bevy::light::{PointLightShadowMap, VolumetricLight};

        let mut app = App::new();
        app.insert_resource(GraphicsSettings { shadows: Level::Low, light_shafts: true, ..default() })
            .init_resource::<PointLightShadowMap>()
            .add_systems(PostUpdate, three_d::lamps);
        let at = |x: f32| (Transform::from_xyz(x, 0.0, 0.0), GlobalTransform::from_xyz(x, 0.0, 0.0));
        let camera = app.world_mut().spawn((MainCamera, at(0.0))).id();
        let lamps = [1.0, 2.0, 3.0, 4.0].map(|x| {
            let light = PointLight { range: 10.0, ..default() };
            app.world_mut().spawn((Lamp, light, at(x), InheritedVisibility::VISIBLE)).id()
        });
        // Off, so it doesn't count although it is closest.
        let off = PointLight { intensity: 0.0, ..default() };
        app.world_mut().spawn((Lamp, off, at(0.0), InheritedVisibility::VISIBLE));
        let casting = |app: &App| {
            lamps.map(|lamp| {
                let lamp = app.world().entity(lamp);
                let casts = lamp.get::<PointLight>().unwrap().shadow_maps_enabled;
                assert_eq!(casts, lamp.contains::<VolumetricLight>());
                casts
            })
        };
        app.update();
        assert_eq!(casting(&app), [true, true, false, false]);
        app.world_mut().entity_mut(camera).insert(GlobalTransform::from_xyz(5.0, 0.0, 0.0));
        app.update();
        assert_eq!(casting(&app), [false, false, true, true]);
        app.world_mut().resource_mut::<GraphicsSettings>().shadows = Level::Off;
        app.update();
        assert_eq!(casting(&app), [false; 4]);
    }
}
