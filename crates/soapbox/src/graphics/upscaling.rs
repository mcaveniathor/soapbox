//! Upscaling with AMD's FSR 3.1, from the crate `bevy_framegen`, as an option
//! in the settings.
//!
//! It draws the scene at a lower resolution and rebuilds the picture from
//! several frames, which also smooths edges. What it can't be combined with is
//! in `GraphicsSettings`.

use std::sync::atomic::{AtomicBool, Ordering};

use bevy::prelude::*;
use bevy::render::camera::MipBias;
use bevy_framegen::{FrameGenPlugin, FrameGenSupport, Technique, UpscalingQuality};

use super::{GraphicsSettings, Upscaling};

/// Found out once, when the renderer starts. There is one graphics card for the whole program.
static SUPPORTED: AtomicBool = AtomicBool::new(false);

/// Whether this graphics card can do it.
pub(super) fn supported() -> bool {
    SUPPORTED.load(Ordering::Relaxed)
}

#[cfg(test)]
pub(super) fn pretend_supported() {
    SUPPORTED.store(true, Ordering::Relaxed);
}

pub(super) struct UpscalingPlugin;

impl Plugin for UpscalingPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(FrameGenPlugin::default());
    }

    // After every `finish`, as the other plugin finds out in its own.
    fn cleanup(&self, app: &mut App) {
        let support = app.world().get_resource::<FrameGenSupport>();
        SUPPORTED.store(support.is_some_and(|s| s.upscaling(Technique::Fsr).is_some()), Ordering::Relaxed);
    }
}

/// Goes before TAA, which needs a `MipBias` of its own.
pub(super) fn camera(e: &mut EntityCommands, s: &GraphicsSettings) {
    let quality = match s.upscaling {
        _ if !s.upscaling_active() => None,
        Upscaling::Off => None,
        Upscaling::Quality => Some(UpscalingQuality::Quality),
        Upscaling::Balanced => Some(UpscalingQuality::Balanced),
        Upscaling::Performance => Some(UpscalingQuality::Performance),
    };
    let Some(quality) = quality else {
        e.remove::<(bevy_framegen::Upscaling, MipBias)>();
        return;
    };
    e.insert(bevy_framegen::Upscaling {
        technique: Technique::Fsr,
        quality,
        sharpness: if s.sharpening { 0.5 } else { 0.0 },
        ..default()
    });
}
