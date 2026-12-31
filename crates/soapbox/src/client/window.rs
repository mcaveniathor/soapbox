//! The window's saved settings: mode, size, vsync and interface size.

use bevy::prelude::*;
use bevy::settings::{ReflectSettingsGroup, SettingsGroup};
use bevy::window::{
    MonitorSelection, PresentMode, PrimaryWindow, VideoModeSelection, WindowMode, WindowPlugin, WindowResolution,
};

use super::AppClientExt;
use super::input::on_steam_deck;
use super::settings::{Row, Tab};

/// How the game window is shown.
#[derive(Reflect, Default, Clone, Copy, PartialEq, Eq, Debug)]
pub enum DisplayMode {
    /// A normal window.
    #[default]
    Windowed,
    /// A window with no border that covers the monitor. Quick to switch away from.
    Borderless,
    /// The game takes over the monitor, at the desktop's resolution.
    Fullscreen,
}

/// Saved to the `[window]` section of the settings file.
///
/// The file can be edited by hand, so values are clamped when used.
#[derive(Resource, SettingsGroup, Reflect, Clone, PartialEq, Debug)]
#[reflect(Resource, SettingsGroup, Default)]
#[settings_group(group = "window")]
pub struct WindowSettings {
    /// Window, borderless or fullscreen.
    pub display_mode: DisplayMode,
    /// Width in windowed mode, in logical pixels.
    pub width: u32,
    /// Height in windowed mode, in logical pixels.
    pub height: u32,
    /// Wait for the monitor before showing each frame.
    pub vsync: bool,
    /// Interface size: 1.0 is normal.
    pub ui_scale: f32,
}

impl Default for WindowSettings {
    fn default() -> Self {
        Self { display_mode: DisplayMode::Windowed, width: 1280, height: 720, vsync: true, ui_scale: 1.0 }
    }
}

const UI_SCALE: std::ops::RangeInclusive<f32> = 0.75..=1.5;

/// Window sizes offered in windowed mode.
#[cfg(any(not(target_arch = "wasm32"), test))]
const SIZES: [(u32, u32); 8] =
    [(1280, 720), (1280, 800), (1366, 768), (1600, 900), (1920, 1080), (2560, 1080), (2560, 1440), (3840, 2160)];

impl WindowSettings {
    /// The Deck's own screen, borderless: its compositor prefers that to
    /// exclusive fullscreen.
    fn steam_deck() -> Self {
        Self { display_mode: DisplayMode::Borderless, height: 800, ..default() }
    }

    fn mode(&self) -> WindowMode {
        match self.display_mode {
            DisplayMode::Windowed => WindowMode::Windowed,
            DisplayMode::Borderless => WindowMode::BorderlessFullscreen(MonitorSelection::Current),
            DisplayMode::Fullscreen => WindowMode::Fullscreen(MonitorSelection::Current, VideoModeSelection::Current),
        }
    }

    fn present_mode(&self) -> PresentMode {
        if self.vsync { PresentMode::AutoVsync } else { PresentMode::AutoNoVsync }
    }

    fn resolution(&self) -> WindowResolution {
        (self.width.clamp(640, 7680), self.height.clamp(360, 4320)).into()
    }

    fn ui_scale(&self) -> f32 {
        if self.ui_scale.is_finite() { self.ui_scale.clamp(*UI_SCALE.start(), *UI_SCALE.end()) } else { 1.0 }
    }

    /// The next larger (or smaller) offered size, wrapping around.
    #[cfg(any(not(target_arch = "wasm32"), test))]
    fn step_size(&mut self, dir: i32) {
        let now = (self.width, self.height);
        let i = SIZES.iter().position(|&s| s == now);
        let next = i.map_or(0, |i| (i as i32 + dir).rem_euclid(SIZES.len() as i32) as usize);
        (self.width, self.height) = SIZES[next];
    }
}

/// Settings that suit the machine, when none were saved yet.
pub(super) fn first_run_defaults(app: &mut App) {
    if on_steam_deck() && !app.world().contains_resource::<WindowSettings>() {
        app.insert_resource(WindowSettings::steam_deck());
    }
}

/// What the window was last given, starting with what it opened with.
#[derive(Resource)]
struct Applied(WindowSettings);

/// Bevy's window plugin, set to open the window as it was saved.
pub(crate) fn primary_window(app: &mut App, title: &str) -> WindowPlugin {
    let settings = app.world().resource::<WindowSettings>().clone();
    app.insert_resource(Applied(settings.clone()));
    #[cfg_attr(not(feature = "steam"), expect(unused_mut))]
    let mut resolution = settings.resolution();
    #[cfg(feature = "steam")]
    if settings.display_mode != DisplayMode::Windowed
        && let Some(size) = crate::steam::fullscreen_size()
    {
        resolution = WindowResolution::new(size.x, size.y);
    }
    WindowPlugin {
        primary_window: Some(Window {
            title: title.into(),
            resolution,
            mode: settings.mode(),
            present_mode: settings.present_mode(),
            // The page around it says how large the game is.
            canvas: cfg!(target_family = "wasm").then(|| "#game".into()),
            fit_canvas_to_parent: true,
            ..default()
        }),
        ..default()
    }
}

pub(super) struct WindowSettingsPlugin;

impl Plugin for WindowSettingsPlugin {
    fn build(&self, app: &mut App) {
        // In a browser, the page and the browser decide the rest.
        #[cfg(not(target_family = "wasm"))]
        app.add_settings_rows(
            Tab::DISPLAY,
            [
                Row::choice(
                    "Display mode",
                    [
                        (DisplayMode::Windowed, "Windowed"),
                        (DisplayMode::Borderless, "Borderless"),
                        (DisplayMode::Fullscreen, "Fullscreen"),
                    ],
                    |s: &mut WindowSettings| &mut s.display_mode,
                )
                .help("Borderless is the quickest to switch away from."),
                Row::custom(
                    "Window size",
                    |s: &mut WindowSettings| format!("{} x {}", s.width, s.height),
                    |s, dir| s.step_size(dir),
                    |s, defaults| (s.width, s.height) = (defaults.width, defaults.height),
                )
                .help("How large the window is in windowed mode.")
                .inactive_when(|s| (s.display_mode != DisplayMode::Windowed).then_some("Windowed only")),
                Row::toggle("VSync", |s: &mut WindowSettings| &mut s.vsync)
                    .help("Stops the picture tearing. Turning it off can make the controls respond faster."),
            ],
        );
        app.add_settings_rows(
            Tab::DISPLAY,
            [Row::slider("Interface size", UI_SCALE, 0.05, |s: &mut WindowSettings| &mut s.ui_scale)
                .shown_as(|v| format!("{:.0}%", v * 100.0))
                .help("Makes menus and text larger or smaller.")],
        )
        .add_systems(Update, (apply_window, apply_ui_scale).run_if(resource_changed::<WindowSettings>));
    }
}

/// Copy mode, size and vsync onto the window, each only when it changed: a
/// window the player resized by hand shouldn't snap back.
fn apply_window(
    settings: Res<WindowSettings>,
    window: Option<Single<&mut Window, With<PrimaryWindow>>>,
    mut applied: ResMut<Applied>,
) {
    let Some(mut window) = window else { return };
    let now = settings.clone();
    let before = std::mem::replace(&mut applied.0, now.clone());
    if before.vsync != now.vsync {
        window.present_mode = now.present_mode();
    }
    let look = |s: &WindowSettings| (s.display_mode, s.width, s.height);
    if look(&before) != look(&now) {
        window.mode = now.mode();
        if now.display_mode == DisplayMode::Windowed {
            let size = now.resolution();
            window.resolution.set(size.width(), size.height());
        }
    }
}

fn apply_ui_scale(settings: Res<WindowSettings>, mut scale: ResMut<UiScale>) {
    let now = settings.ui_scale();
    if scale.0 != now {
        scale.0 = now;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hand_edited_values_are_clamped() {
        let s = WindowSettings { width: 0, height: 999_999, ui_scale: f32::NAN, ..default() };
        assert_eq!((s.resolution().width(), s.resolution().height()), (640.0, 4320.0));
        assert_eq!(s.ui_scale(), 1.0);
        assert_eq!(WindowSettings { ui_scale: 50.0, ..default() }.ui_scale(), 1.5);
    }

    #[test]
    fn a_change_during_startup_reaches_the_window() {
        let mut app = App::new();
        app.init_resource::<WindowSettings>();
        let window = primary_window(&mut app, "Game").primary_window.unwrap();
        let window = app.world_mut().spawn((window, PrimaryWindow)).id();
        app.add_systems(Startup, |mut s: ResMut<WindowSettings>| {
            s.vsync = false;
            s.display_mode = DisplayMode::Borderless;
        });
        app.add_systems(Update, apply_window.run_if(resource_changed::<WindowSettings>));
        app.update();
        let get = |app: &App| app.world().get::<Window>(window).unwrap().clone();
        assert_eq!(get(&app).present_mode, PresentMode::AutoNoVsync);
        assert_eq!(get(&app).mode, WindowMode::BorderlessFullscreen(MonitorSelection::Current));

        // A window the player resized keeps its size when something else changes.
        app.world_mut().resource_mut::<WindowSettings>().display_mode = DisplayMode::Windowed;
        app.update();
        app.world_mut().get_mut::<Window>(window).unwrap().resolution.set(1000.0, 700.0);
        app.world_mut().resource_mut::<WindowSettings>().vsync = true;
        app.update();
        assert_eq!(get(&app).present_mode, PresentMode::AutoVsync);
        assert_eq!(get(&app).resolution.width(), 1000.0);
    }

    #[test]
    fn sizes_wrap_and_recover() {
        let mut s = WindowSettings::default();
        s.step_size(-1);
        assert_eq!((s.width, s.height), (3840, 2160));
        s.step_size(1);
        assert_eq!((s.width, s.height), (1280, 720));
        s.width = 1000;
        s.step_size(1);
        assert_eq!((s.width, s.height), SIZES[0]);
    }
}
