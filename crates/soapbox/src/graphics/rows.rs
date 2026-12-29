//! The graphics rows of the settings page.

use bevy::prelude::*;

use super::*;
use crate::client::{AppClientExt, Row, Tab};

type G = GraphicsSettings;

pub(super) fn add(app: &mut App) {
    if cfg!(any(feature = "2d", feature = "3d")) {
        app.add_settings_rows(
            Tab::DISPLAY,
            [Row::slider("Brightness", BRIGHTNESS, 0.1, |s: &mut G| &mut s.brightness)
                .shown_as(|v| format!("{v:+.1}"))],
        );
    }
    app.add_settings_rows(
        Tab::DISPLAY,
        [Row::toggle("Show FPS", |s: &mut G| &mut s.show_fps).help("Frames per second, in the top-left corner.")],
    );
    #[cfg(feature = "3d")]
    rows_3d(app);
    #[cfg(all(feature = "2d", not(feature = "3d")))]
    rows_2d(app);
}

#[cfg(all(feature = "2d", not(feature = "3d")))]
fn rows_2d(app: &mut App) {
    use AntiAliasing as A;
    app.add_settings_rows(
        Tab::QUALITY,
        [
            Row::choice(
                "Anti-aliasing",
                [(A::Off, "Off"), (A::Fxaa, "FXAA"), (A::Smaa, "SMAA"), (A::Msaa4, "MSAA 4x")],
                |s: &mut G| &mut s.anti_aliasing,
            )
            .help("Smooths jagged edges."),
            bloom(),
            lens_effects(),
        ],
    );
}

#[cfg(any(feature = "2d", feature = "3d"))]
fn bloom() -> Row<G> {
    use BloomLevel as B;
    Row::choice("Bloom", [(B::Off, "Off"), (B::Subtle, "Subtle"), (B::Strong, "Strong")], |s: &mut G| &mut s.bloom)
        .help("Glow around bright things.")
}

#[cfg(any(feature = "2d", feature = "3d"))]
fn lens_effects() -> Row<G> {
    Row::toggle("Lens effects", |s: &mut G| &mut s.lens_effects)
        .help("Darker corners and a touch of colour fringing, like a real camera lens.")
}

#[cfg(feature = "3d")]
fn rows_3d(app: &mut App) {
    use crate::scene::SceneLook;
    use AntiAliasing as A;
    const LEVELS: [(Level, &str); 5] = [
        (Level::Off, "Off"),
        (Level::Low, "Low"),
        (Level::Medium, "Medium"),
        (Level::High, "High"),
        (Level::Ultra, "Ultra"),
    ];
    let no_upscaling = |on: bool, s: &G| (on && s.upscaling_active()).then_some("Off with upscaling");
    let needs_shadows = |on: bool, s: &G| (on && s.shadows == Level::Off).then_some("Needs shadows");

    app.add_settings_rows(
        Tab::QUALITY,
        [
            Row::custom(
                "Quality preset",
                |s: &mut G| Preset::detect(s).map_or("Custom".into(), |p| format!("{p:?}")),
                step_preset,
                // The rows it stands for reset themselves.
                |_, _| {},
            )
            .help(if WEBGL {
                "Sets the rows below, plus bloom."
            } else {
                "Sets the rows below, plus bloom and light shafts."
            }),
            Row::choice(
                "Anti-aliasing",
                [(A::Off, "Off"), (A::Fxaa, "FXAA"), (A::Smaa, "SMAA"), (A::Msaa4, "MSAA 4x"), (A::Taa, "TAA")]
                    .into_iter()
                    .filter(|(a, _)| !WEBGL || *a != A::Taa),
                |s: &mut G| &mut s.anti_aliasing,
            )
            .help(if WEBGL {
                "Smooths jagged edges. SMAA and FXAA are cheap."
            } else {
                "TAA is smoothest. SMAA and FXAA are cheap. MSAA is sharp but turns off ambient occlusion."
            })
            .inactive_when(|s| {
                if s.upscaling_active() {
                    return Some("Done by upscaling");
                }
                (s.anti_aliasing == A::Msaa4 && s.ray_tracing_active()).then_some("TAA with ray tracing")
            }),
            Row::toggle("Sharpening", |s: &mut G| &mut s.sharpening)
                .help("Restores detail softened by anti-aliasing. Cheap.")
                .inactive_when(|s| {
                    (s.sharpening && s.anti_aliasing == A::Off && !s.upscaling_active())
                        .then_some("Needs anti-aliasing")
                }),
            Row::choice("Shadows", LEVELS, |s: &mut G| &mut s.shadows)
                .help("Often the largest single cost on older graphics cards.")
                .inactive_when(|s| (s.ray_tracing_active() && !s.light_shafts).then_some("Ray traced")),
            Row::toggle("Contact shadows", |s: &mut G| &mut s.contact_shadows)
                .help("Fine shadows where things touch. Cheap.")
                .inactive_when(move |s| {
                    if s.ray_tracing_active() {
                        return Some("Ray traced");
                    }
                    no_upscaling(s.contact_shadows, s).or(needs_shadows(s.contact_shadows, s))
                }),
            Row::choice("Ambient occlusion", LEVELS, |s: &mut G| &mut s.ambient_occlusion)
                .help("Soft shading in creases and corners. Not available with MSAA.")
                .inactive_when(|s| {
                    if s.ray_tracing_active() {
                        return Some("Ray traced");
                    }
                    let msaa = s.anti_aliasing_active(true) == A::Msaa4;
                    (s.ambient_occlusion != Level::Off && msaa).then_some("Off with MSAA")
                }),
            Row::choice(
                "Model detail",
                [(Detail::Low, "Low"), (Detail::Medium, "Medium"), (Detail::High, "High"), (Detail::Ultra, "Ultra")],
                |s: &mut G| &mut s.model_detail,
            )
            .help("How soon things get simpler with distance. Ultra keeps full detail everywhere."),
        ],
    );
    #[cfg(feature = "upscaling")]
    app.add_settings_rows(
        Tab::QUALITY,
        [Row::choice(
            "Upscaling",
            [
                (Upscaling::Off, "Off"),
                (Upscaling::Quality, "FSR Quality"),
                (Upscaling::Balanced, "FSR Balanced"),
                (Upscaling::Performance, "FSR Performance"),
            ],
            |s: &mut G| &mut s.upscaling,
        )
        .help("Draws fewer pixels and rebuilds the rest. Faster at high resolutions, and a little softer.")
        .inactive_when(|s| {
            if s.upscaling == Upscaling::Off || s.upscaling_active() {
                return None;
            }
            Some(if s.ray_tracing_active() { "Off with ray tracing" } else { "GPU not supported" })
        })],
    );
    #[cfg(feature = "ray-tracing")]
    app.add_settings_rows(
        Tab::QUALITY,
        [Row::toggle("Ray tracing", |s: &mut G| &mut s.ray_tracing)
            .help("Real shadows, reflections and bounced light. Needs a fast graphics card.")
            .inactive_when(|s| (s.ray_tracing && !s.ray_tracing_active()).then_some("GPU not supported"))],
    );
    app.add_settings_rows(
        Tab::EFFECTS,
        [
            bloom(),
            Row::toggle("Light shafts", |s: &mut G| &mut s.light_shafts)
                .help("Visible rays of light through haze. Expensive.")
                .inactive_in(move |s, world| {
                    if world.resource::<SceneLook>().haze.is_none() {
                        return Some("Not in this scene");
                    }
                    no_upscaling(s.light_shafts, s).or(needs_shadows(s.light_shafts, s))
                }),
            Row::choice(
                "Depth of field",
                [(DofMode::Off, "Off"), (DofMode::Gaussian, "Gaussian"), (DofMode::Bokeh, "Bokeh")],
                |s: &mut G| &mut s.depth_of_field,
            )
            .help("Blurs what the camera isn't focused on. Bokeh is prettier and costs more.")
            .inactive_when(move |s| no_upscaling(s.depth_of_field != DofMode::Off, s)),
            Row::toggle("Motion blur", |s: &mut G| &mut s.motion_blur)
                .help("Blurs fast movement.")
                .inactive_when(move |s| no_upscaling(s.motion_blur, s)),
            lens_effects(),
            Row::toggle("Distance fog", |s: &mut G| &mut s.fog)
                .help("Haze that hides the far distance.")
                .inactive_in(|_, world| world.resource::<SceneLook>().fog.is_none().then_some("Not in this scene")),
        ],
    );
    if WEBGL {
        for (tab, label) in [
            (Tab::QUALITY, "Sharpening"),
            (Tab::QUALITY, "Contact shadows"),
            (Tab::QUALITY, "Ambient occlusion"),
            (Tab::EFFECTS, "Light shafts"),
            (Tab::EFFECTS, "Depth of field"),
            (Tab::EFFECTS, "Motion blur"),
        ] {
            app.remove_settings_row(tab, label);
        }
    }
}

#[cfg(feature = "3d")]
fn step_preset(s: &mut G, dir: i32) {
    let next = match Preset::detect(s) {
        Some(p) => {
            let n = Preset::ALL.len() as i32;
            Preset::ALL[(p as i32 + dir).rem_euclid(n) as usize]
        }
        // From a custom mix, left goes down a notch and right goes up.
        None if dir < 0 => Preset::Medium,
        None => Preset::High,
    };
    next.apply(s);
}
