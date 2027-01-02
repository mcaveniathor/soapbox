//! What makes a [cue](mod@crate::cues) felt: the camera shakes, the gamepad
//! rumbles, the screen flashes, particles fly and a sound plays.
//!
//! ```no_run
//! # use soapbox::prelude::*;
//! # #[cfg(all(feature = "2d", feature = "audio"))] {
//! # #[cfg(feature = "multiplayer")]
//! # use serde::{Deserialize, Serialize};
//! # #[cfg_attr(feature = "multiplayer", derive(Serialize, Deserialize))]
//! # #[derive(Clone)]
//! # struct Blast { at: Vec3 }
//! # #[derive(Resource)]
//! # struct Sounds { blast: Handle<AudioSample> }
//! fn blast(blast: On<Cue<Blast>>, sounds: Res<Sounds>, mut feel: Feel) {
//!     let at = blast.what.at;
//!     let near = feel.nearness(at, 800.0);
//!     feel.shake(0.7 * near)
//!         .rumble(0.8 * near, 0.4 * near, 0.25)
//!         .flash(Color::srgba(1.0, 0.9, 0.7, 0.3 * near), 0.2)
//!         .burst(at, Burst::new(Color::srgb(1.0, 0.6, 0.2), 30, 300.0, 6.0))
//!         .sound(sounds.blast.clone(), near);
//! }
//! # }
//! ```
//!
//! Nothing has to be set up for it, other than the
//! [`MainCamera`](crate::scene::MainCamera) that shakes. Players can turn each
//! of these down in the settings, so call them without asking whether they
//! want it.
//!
//! [`Feel`] also works in any other system, for what isn't a cue.
#![cfg_attr(not(any(feature = "2d", feature = "3d")), allow(rustdoc::broken_intra_doc_links))]

use std::time::Duration;

use bevy::ecs::system::SystemParam;
use bevy::input::gamepad::{GamepadRumbleIntensity, GamepadRumbleRequest};
use bevy::prelude::*;
use bevy::settings::{ReflectSettingsGroup, SettingsGroup};

use crate::client::{ActiveDevice, AppClientExt, Row, Tab};

#[cfg(any(feature = "2d", feature = "3d"))]
mod burst;
#[cfg(any(feature = "2d", feature = "3d"))]
mod shake;

#[cfg(any(feature = "2d", feature = "3d"))]
pub use burst::Burst;

/// How much of it the player wants, saved to the `[feel]` section of the
/// settings file. Each goes from 0 (none) to 1 (as the game made it);
/// hand-edited values are clamped.
#[derive(Resource, SettingsGroup, Reflect, Clone, PartialEq, Debug)]
#[reflect(Resource, SettingsGroup, Default)]
#[settings_group(group = "feel")]
pub struct FeelSettings {
    /// The camera shakes.
    pub shake: f32,
    /// The whole screen lights up.
    pub flashes: f32,
    /// The gamepad rumbles.
    pub rumble: f32,
}

impl Default for FeelSettings {
    fn default() -> Self {
        Self { shake: 1.0, flashes: 1.0, rumble: 1.0 }
    }
}

/// A number from 0 to 1, whatever a game or a settings file says.
fn share(v: f32) -> f32 {
    if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 }
}

pub(crate) struct FeelPlugin;

impl Plugin for FeelPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Flash>().add_systems(PostUpdate, show_flash.before(bevy::ui::UiSystems::Prepare));
        #[cfg(any(feature = "2d", feature = "3d"))]
        app.add_plugins((shake::plugin, burst::plugin));
        add_rows(app);
    }
}

fn add_rows(app: &mut App) {
    type F = FeelSettings;
    fn amount(label: &str, field: impl Fn(&mut F) -> &mut f32 + Send + Sync + 'static) -> Row<F> {
        Row::slider(label, 0.0..=1.0, 0.1, field)
            .shown_as(|v| if v <= 0.0 { "Off".into() } else { format!("{:.0}%", v * 100.0) })
    }
    #[cfg(any(feature = "2d", feature = "3d"))]
    app.add_settings_rows(
        Tab::EFFECTS,
        [amount("Camera shake", |s| &mut s.shake).help("Turn it down if it makes you feel unwell.")],
    );
    app.add_settings_rows(
        Tab::EFFECTS,
        [amount("Screen flashes", |s| &mut s.flashes).help("The whole screen lighting up, such as when you are hit.")],
    )
    .add_settings_rows(Tab::CONTROLS, [amount("Gamepad rumble", |s| &mut s.rumble)]);
}

/// Shakes, rumbles, flashes, throws particles and plays sounds. A system asks
/// for it as a parameter.
///
/// Each part comes on top of what is still going on, up to a limit, so it
/// doesn't matter how many cues come at once.
#[derive(SystemParam)]
pub struct Feel<'w, 's> {
    settings: Res<'w, FeelSettings>,
    device: Res<'w, ActiveDevice>,
    pads: Query<'w, 's, Entity, With<Gamepad>>,
    rumbles: MessageWriter<'w, GamepadRumbleRequest>,
    flash: ResMut<'w, Flash>,
    time: Res<'w, Time<Real>>,
    #[cfg(any(feature = "2d", feature = "3d"))]
    shake: ResMut<'w, shake::Shake>,
    #[cfg(any(feature = "2d", feature = "3d"))]
    camera: Query<'w, 's, (&'static GlobalTransform, &'static Projection), With<crate::scene::MainCamera>>,
    #[cfg(any(feature = "2d", feature = "3d"))]
    bursts: burst::Bursts<'w, 's>,
    #[cfg(feature = "audio")]
    sounds: Commands<'w, 's>,
}

impl Feel<'_, '_> {
    /// Rumble the gamepad for this many seconds, if the player uses one.
    /// `strong` is the heavy, slow motor and `weak` the light, quick one, both
    /// from 0 to 1.
    pub fn rumble(&mut self, strong: f32, weak: f32, seconds: f32) -> &mut Self {
        let wanted = share(self.settings.rumble);
        let intensity =
            GamepadRumbleIntensity { strong_motor: share(strong) * wanted, weak_motor: share(weak) * wanted };
        let felt = intensity.strong_motor > 0.0 || intensity.weak_motor > 0.0;
        // It would buzz on the table while they play with the keyboard.
        if felt && self.device.gamepad {
            let duration = Duration::try_from_secs_f32(seconds).unwrap_or_default().min(LONGEST_RUMBLE);
            for gamepad in &self.pads {
                self.rumbles.write(GamepadRumbleRequest::Add { duration, intensity, gamepad });
            }
        }
        self
    }

    /// Lay this colour over the screen and let it fade in this many seconds.
    /// Its alpha says how strong it starts; 0.3 is a lot. It is drawn below the
    /// game's interface.
    ///
    /// Quick flashes can cause seizures. So there are at most three in a second,
    /// and others are left out unless they are stronger.
    pub fn flash(&mut self, color: Color, seconds: f32) -> &mut Self {
        let alpha = share(color.alpha()) * share(self.settings.flashes);
        self.flash.start(color.with_alpha(alpha), seconds, self.time.elapsed());
        self
    }

    /// Shake the [`MainCamera`](crate::scene::MainCamera). 0.2 is a nudge, such
    /// as firing a gun, and 1 is an explosion next to the player. Several add up,
    /// but never to more than 1.
    ///
    /// Only what is drawn shakes. The camera's `Transform` stays as it is.
    #[cfg(any(feature = "2d", feature = "3d"))]
    pub fn shake(&mut self, strength: f32) -> &mut Self {
        self.shake.add(share(strength));
        self
    }

    /// How near a place in the world is to what the
    /// [`MainCamera`](crate::scene::MainCamera) looks at: 1 when it is there, and
    /// 0 from `reach` on. Multiply the strength of other things with it, so that
    /// what is far away is felt less.
    ///
    /// In 2D that is the middle of the view, and in 3D the camera itself.
    #[cfg(any(feature = "2d", feature = "3d"))]
    pub fn nearness(&self, at: Vec3, reach: f32) -> f32 {
        let Some((camera, lens)) = self.camera.iter().next() else { return 0.0 };
        let way = at - camera.translation();
        let distance = match lens {
            // How far back a flat camera stands makes no difference to the picture.
            Projection::Orthographic(_) => way.reject_from(*camera.forward()).length(),
            _ => way.length(),
        };
        share(1.0 - distance / reach)
    }

    /// Throw particles from a place in the world.
    #[cfg(any(feature = "2d", feature = "3d"))]
    pub fn burst(&mut self, at: Vec3, burst: Burst) -> &mut Self {
        self.bursts.throw(at, &burst);
        self
    }

    /// Play a sound once, with this loudness from 0 to 1. The pitch is a little
    /// different each time, so that many of the same don't sound like a machine.
    /// For anything else, spawn a [`sound`](crate::audio::sound) yourself.
    #[cfg(feature = "audio")]
    pub fn sound(&mut self, sound: Handle<crate::audio::AudioSample>, level: f32) -> &mut Self {
        use crate::audio::{Bus, PlaybackSettings};

        let level = share(level);
        if level > 0.0 {
            // Any number that is never twice the same will do.
            let turn = (self.time.elapsed_secs_f64() * 997.0).fract();
            let speed = PlaybackSettings::default().with_speed(0.94 + 0.12 * turn);
            self.sounds.spawn((crate::audio::sound(sound, Bus::Effects, level), speed));
        }
        self
    }
}

/// A gamepad shouldn't be left rumbling by a wrong number.
const LONGEST_RUMBLE: Duration = Duration::from_secs(5);

/// The least time between two flashes.
const BETWEEN_FLASHES: Duration = Duration::from_millis(334);

/// What lies over the screen. There is only one, so that several at once
/// aren't brighter than the strongest.
#[derive(Resource, Default)]
struct Flash {
    color: Color,
    start: Duration,
    seconds: f32,
}

impl Flash {
    fn start(&mut self, color: Color, seconds: f32, now: Duration) {
        let soon = self.seconds > 0.0 && now < self.start + BETWEEN_FLASHES;
        let nothing = color.alpha() <= 0.0 || seconds <= 0.0 || !seconds.is_finite();
        if nothing || (soon && color.alpha() <= self.color.alpha()) {
            return;
        }
        *self = Self { color, start: now, seconds };
    }

    /// How strong it still is.
    fn alpha(&self, now: Duration) -> f32 {
        if self.seconds <= 0.0 {
            return 0.0;
        }
        self.color.alpha() * share(1.0 - now.saturating_sub(self.start).as_secs_f32() / self.seconds)
    }
}

#[derive(Component)]
struct FlashNode;

/// In real time, so that a paused game doesn't stay red.
fn show_flash(
    flash: Res<Flash>,
    time: Res<Time<Real>>,
    mut node: Query<(Entity, &mut BackgroundColor), With<FlashNode>>,
    mut commands: Commands,
) {
    let alpha = flash.alpha(time.elapsed());
    let color = BackgroundColor(flash.color.with_alpha(alpha));
    match node.single_mut() {
        Ok((node, _)) if alpha <= 0.0 => commands.entity(node).despawn(),
        Ok((_, mut shown)) => _ = shown.set_if_neq(color),
        Err(_) if alpha > 0.0 => {
            let everywhere =
                Node { position_type: PositionType::Absolute, width: percent(100), height: percent(100), ..default() };
            commands.spawn((FlashNode, everywhere, color, GlobalZIndex(-1), Pickable::IGNORE));
        }
        Err(_) => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flashes_are_never_quick_and_always_end() {
        let ms = Duration::from_millis;
        let red = |alpha| Color::srgba(1.0, 0.0, 0.0, alpha);
        let mut flash = Flash::default();
        flash.start(red(0.2), 0.1, ms(0));
        assert_eq!(flash.alpha(ms(0)), 0.2);
        // Weaker or as strong, and too soon.
        flash.start(red(0.2), 0.1, ms(200));
        assert_eq!(flash.alpha(ms(200)), 0.0);
        // What matters more still shows.
        flash.start(red(0.4), 0.1, ms(200));
        assert_eq!(flash.alpha(ms(200)), 0.4);
        flash.start(red(0.1), 0.1, ms(600));
        assert_eq!(flash.alpha(ms(600)), 0.1);
        flash.start(red(0.9), f32::NAN, ms(1000));
        assert_eq!(flash.alpha(ms(1000)), 0.0);
    }

    #[test]
    fn a_broken_settings_file_is_no_problem() {
        assert_eq!([f32::NAN, -3.0, 0.5, 40.0].map(share), [0.0, 0.0, 0.5, 1.0]);
    }

    #[cfg(all(feature = "audio", feature = "3d"))]
    #[test]
    fn a_sound_is_heard_once_and_as_loud_as_asked() {
        use crate::audio::tests::rendered::{FRAME, Heard, RATE, loudness};
        use crate::audio::{AudioSample, samples};
        use bevy::ecs::system::RunSystemOnce;

        let mut heard = Heard::new();
        let app = &mut heard.app;
        app.init_asset::<Mesh>().init_asset::<StandardMaterial>().add_message::<GamepadRumbleRequest>();
        app.init_resource::<FeelSettings>().init_resource::<ActiveDevice>().init_resource::<Flash>();
        shake::plugin(app);
        burst::plugin(app);

        // Ten frames long.
        let tone = (0..FRAME * 10).map(|i| (i as f32 / RATE as f32 * 440.0 * std::f32::consts::TAU).sin() * 0.3);
        let tone = samples(tone.collect::<Vec<_>>(), RATE);
        let tone = app.world_mut().resource_mut::<Assets<AudioSample>>().add(tone);
        let mut play = |level: f32| {
            let tone = tone.clone();
            let world = heard.app.world_mut();
            world.run_system_once(move |mut feel: Feel| _ = feel.sound(tone.clone(), level)).unwrap();
            let [during, after] = [30, 10].map(|frames| loudness(&heard.play(frames)[0]));
            assert!(after < during.max(0.001) * 0.01, "it still plays: {after}");
            during
        };
        let (full, half, none) = (play(1.0), play(0.5), play(0.0));
        assert!(full > 0.02, "nothing to hear: {full}");
        // As with every volume here, half of it is a quarter of the wave, which sounds like half.
        assert!((half / full - 0.25).abs() < 0.03, "half as loud: {half} and {full}");
        assert_eq!(none, 0.0);
    }
}
