//! Pictures of the buttons on the player's own controller, from Steam Input.

use std::ffi::CStr;
use std::path::PathBuf;
use std::time::Duration;

use bevy::asset::RenderAssetUsages;
use bevy::image::{CompressedImageFormats, ImageSampler, ImageType};
use bevy::prelude::*;
use bevy::time::common_conditions::on_timer;
use steamworks::sys;

use crate::client::{ButtonArt, PadStyle, on_steam_deck};

pub(super) struct ButtonArtPlugin;

impl Plugin for ButtonArtPlugin {
    fn build(&self, app: &mut App) {
        // Controllers come and go, and Steam has no event for it.
        app.add_systems(Update, refresh.run_if(on_timer(Duration::from_secs(2))));
    }
}

/// Load the art of the first controller, when it's a different one.
fn refresh(mut art: ResMut<ButtonArt>, mut images: ResMut<Assets<Image>>, mut last: Local<Option<(u64, u32)>>) {
    let Some(found) = glyph_paths() else { return };
    if *last == Some(found.source) {
        return;
    }
    *last = Some(found.source);
    let mut load = |path: &PathBuf| {
        let bytes = std::fs::read(path).ok()?;
        let png = ImageType::Extension("png");
        let (formats, sampler) = (CompressedImageFormats::NONE, ImageSampler::linear());
        let image = Image::from_buffer(&bytes, png, formats, true, sampler, RenderAssetUsages::RENDER_WORLD).ok()?;
        Some(images.add(image))
    };
    let images = found.paths.iter().filter_map(|(button, path)| Some((*button, load(path)?))).collect();
    *art = ButtonArt { style: Some(found.style), images };
}

struct Found {
    style: PadStyle,
    paths: Vec<(GamepadButton, PathBuf)>,
    /// (controller handle, controller type), to tell when it changed.
    source: (u64, u32),
}

/// The buttons prompts can show, with their Xbox-layout origin (which
/// Steam translates to the real controller) and the Steam Deck origin.
const BUTTONS: [(GamepadButton, sys::EXboxOrigin, sys::EInputActionOrigin); 16] = {
    use GamepadButton as B;
    use sys::EInputActionOrigin as D;
    use sys::EXboxOrigin as X;
    [
        (B::South, X::k_EXboxOrigin_A, D::k_EInputActionOrigin_SteamDeck_A),
        (B::East, X::k_EXboxOrigin_B, D::k_EInputActionOrigin_SteamDeck_B),
        (B::West, X::k_EXboxOrigin_X, D::k_EInputActionOrigin_SteamDeck_X),
        (B::North, X::k_EXboxOrigin_Y, D::k_EInputActionOrigin_SteamDeck_Y),
        (B::DPadUp, X::k_EXboxOrigin_DPad_North, D::k_EInputActionOrigin_SteamDeck_DPad_North),
        (B::DPadDown, X::k_EXboxOrigin_DPad_South, D::k_EInputActionOrigin_SteamDeck_DPad_South),
        (B::DPadLeft, X::k_EXboxOrigin_DPad_West, D::k_EInputActionOrigin_SteamDeck_DPad_West),
        (B::DPadRight, X::k_EXboxOrigin_DPad_East, D::k_EInputActionOrigin_SteamDeck_DPad_East),
        (B::LeftTrigger, X::k_EXboxOrigin_LeftBumper, D::k_EInputActionOrigin_SteamDeck_L1),
        (B::RightTrigger, X::k_EXboxOrigin_RightBumper, D::k_EInputActionOrigin_SteamDeck_R1),
        (B::LeftTrigger2, X::k_EXboxOrigin_LeftTrigger_Pull, D::k_EInputActionOrigin_SteamDeck_L2),
        (B::RightTrigger2, X::k_EXboxOrigin_RightTrigger_Pull, D::k_EInputActionOrigin_SteamDeck_R2),
        (B::LeftThumb, X::k_EXboxOrigin_LeftStick_Click, D::k_EInputActionOrigin_SteamDeck_L3),
        (B::RightThumb, X::k_EXboxOrigin_RightStick_Click, D::k_EInputActionOrigin_SteamDeck_R3),
        (B::Select, X::k_EXboxOrigin_View, D::k_EInputActionOrigin_SteamDeck_View),
        (B::Start, X::k_EXboxOrigin_Menu, D::k_EInputActionOrigin_SteamDeck_Menu),
    ]
};

fn style_of(t: sys::ESteamInputType) -> PadStyle {
    use sys::ESteamInputType as T;
    match t {
        T::k_ESteamInputType_SteamDeckController => PadStyle::Deck,
        T::k_ESteamInputType_PS3Controller
        | T::k_ESteamInputType_PS4Controller
        | T::k_ESteamInputType_PS5Controller => PadStyle::PlayStation,
        T::k_ESteamInputType_XBox360Controller | T::k_ESteamInputType_XBoxOneController => PadStyle::Xbox,
        T::k_ESteamInputType_SwitchProController
        | T::k_ESteamInputType_SwitchJoyConPair
        | T::k_ESteamInputType_SwitchJoyConSingle => PadStyle::Nintendo,
        _ => PadStyle::Generic,
    }
}

/// Paths to Steam's glyph images for the first connected controller (or
/// the Deck's own controls, on a Deck). `None` if Steam Input has none.
/// Only call while the Steam API is initialized.
fn glyph_paths() -> Option<Found> {
    // SAFETY: the Steam API is initialized (this plugin is
    // only added then) and stays up for the life of the game.
    // Every pointer passed in is either the interface Steam returned or
    // a buffer of the size Steam documents (STEAM_INPUT_MAX_COUNT).
    // Returned strings are owned by Steam and copied out immediately.
    unsafe {
        let si = sys::SteamAPI_SteamInput_v006();
        if si.is_null() || !sys::SteamAPI_ISteamInput_Init(si, false) {
            return None;
        }
        sys::SteamAPI_ISteamInput_RunFrame(si, false);
        let mut handles = [0u64; sys::STEAM_INPUT_MAX_COUNT as usize];
        let n = sys::SteamAPI_ISteamInput_GetConnectedControllers(si, handles.as_mut_ptr());
        let handle = (n > 0).then_some(handles[0]);
        let (style, kind) = match handle {
            Some(h) => {
                let t = sys::SteamAPI_ISteamInput_GetInputTypeForHandle(si, h);
                (style_of(t), t as u32)
            }
            None if on_steam_deck() => (PadStyle::Deck, u32::MAX),
            None => return None,
        };
        let mut paths = Vec::new();
        for (button, xbox, deck) in BUTTONS {
            let origin = match handle {
                Some(h) => sys::SteamAPI_ISteamInput_GetActionOriginFromXboxOrigin(si, h, xbox),
                None => deck,
            };
            let size = sys::ESteamInputGlyphSize::k_ESteamInputGlyphSize_Large;
            let p = sys::SteamAPI_ISteamInput_GetGlyphPNGForActionOrigin(si, origin, size, 0);
            if p.is_null() {
                continue;
            }
            let path = PathBuf::from(CStr::from_ptr(p).to_string_lossy().into_owned());
            if path.is_file() {
                paths.push((button, path));
            }
        }
        Some(Found { style, paths, source: (handle.unwrap_or(0), kind) })
    }
}
