//! Sound: volumes the player can set, loops that fade between screens, and
//! the menus' own sounds.
//!
//! Anything Bevy can play works. Give the entity a [`Mix`] and its volume
//! follows the player's settings, also while it plays:
//!
//! ```no_run
//! # use soapbox::prelude::*;
//! fn start(mut commands: Commands, assets: Res<AssetServer>) {
//!     // Music for the menu that fades out when a game starts.
//!     commands.spawn((
//!         AudioPlayer::new(assets.load("menu.ogg")),
//!         Mix::new(Bus::Music, 0.7),
//!         Loop::during([Screen::Menu, Screen::Lobby]),
//!     ));
//! }
//!
//! fn shoot(mut commands: Commands, assets: Res<AssetServer>) {
//!     commands.spawn(sound::<AudioSource>(assets.load("shot.ogg"), Bus::Effects, 0.9));
//! }
//! ```

use std::sync::Arc;
use std::time::Duration;

use bevy::audio::{
    AddAudioSource, AudioSinkPlayback, ChannelCount, Decodable, PlaybackMode, SampleRate, Source, Volume,
};
use bevy::prelude::*;
use bevy::settings::{ReflectSettingsGroup, SettingsGroup};

use crate::Screen;
use crate::client::{AppClientExt, Menu, PauseMode, Row, Tab, UiSound};

/// Volumes, saved to the `[audio]` section of the settings file. Each goes
/// from 0 (silent) to 1 (full); hand-edited values are clamped.
#[derive(Resource, SettingsGroup, Reflect, Clone, PartialEq, Debug)]
#[reflect(Resource, SettingsGroup, Default)]
#[settings_group(group = "audio")]
pub struct AudioSettings {
    /// Everything at once.
    pub master: f32,
    /// Music.
    pub music: f32,
    /// Sound effects, including the menus'.
    pub effects: f32,
    /// People talking.
    pub voice: f32,
}

impl Default for AudioSettings {
    fn default() -> Self {
        Self { master: 0.8, music: 0.6, effects: 0.85, voice: 1.0 }
    }
}

/// Which volume setting a sound follows, as well as the master volume.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Reflect)]
#[allow(missing_docs)]
pub enum Bus {
    Music,
    Effects,
    Voice,
}

impl AudioSettings {
    /// What to multiply a sound's own loudness by.
    pub fn gain(&self, bus: Bus) -> f32 {
        let level = |v: f32| if v.is_finite() { v.clamp(0.0, 1.0) } else { 1.0 };
        let bus = match bus {
            Bus::Music => self.music,
            Bus::Effects => self.effects,
            Bus::Voice => self.voice,
        };
        // Squared, so the slider feels even: half-way sounds about half as loud.
        (level(self.master) * level(bus)).powi(2)
    }
}

/// Ties a sound to the player's volume settings.
#[derive(Component, Clone, Debug)]
pub struct Mix {
    /// The setting it follows.
    pub bus: Bus,
    /// Its own loudness, from 0 to 1.
    pub level: f32,
    /// Stop while the game is paused. On for effects, off for music and voice.
    pub pauses: bool,
}

impl Mix {
    /// A sound with this loudness on this bus.
    pub fn new(bus: Bus, level: f32) -> Self {
        Self { bus, level, pauses: bus == Bus::Effects }
    }

    /// Set whether it stops while the game is paused.
    pub fn pausing(self, pauses: bool) -> Self {
        Self { pauses, ..self }
    }
}

/// A sound that repeats, faded in and out. It keeps playing silently while
/// it is faded out, so it doesn't start over.
#[derive(Component, Clone, Debug)]
pub struct Loop {
    /// Fade in on these screens and out on the others. If it's empty, the
    /// game changes [`target`](Self::target) itself.
    pub screens: Vec<Screen>,
    /// What it is fading towards: 0 is silent, 1 is its full level.
    pub target: f32,
    /// How many seconds a fade takes, roughly.
    pub fade: f32,
    /// Goes quieter while someone talks; see [`Ducking`].
    pub ducks: bool,
    now: f32,
}

impl Loop {
    /// Play on these screens.
    pub fn during(screens: impl IntoIterator<Item = Screen>) -> Self {
        Self { screens: screens.into_iter().collect(), target: 0.0, fade: 1.2, ducks: true, now: 0.0 }
    }

    /// Let the game set `target`, starting from silence.
    pub fn manual() -> Self {
        Self::during([])
    }
}

/// How loud loops play right now because of something more important, from 0
/// to 1. Voice chat turns it down while someone talks.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct Ducking(pub f32);

impl Default for Ducking {
    fn default() -> Self {
        Self(1.0)
    }
}

/// Play a sound once.
pub fn sound<S: Asset + Decodable>(sound: Handle<S>, bus: Bus, level: f32) -> impl Bundle {
    (
        AudioPlayer(sound),
        PlaybackSettings { mode: PlaybackMode::Despawn, ..PlaybackSettings::ONCE },
        Mix::new(bus, level),
    )
}

/// A sound made by the program rather than read from a file: one channel of
/// samples between -1 and 1.
#[derive(Asset, TypePath, Clone, Debug)]
pub struct Samples {
    samples: Arc<[f32]>,
    rate: SampleRate,
}

impl Samples {
    /// These samples, at this many per second.
    ///
    /// # Panics
    ///
    /// If `rate` is 0.
    pub fn new(samples: impl Into<Arc<[f32]>>, rate: u32) -> Self {
        Self { samples: samples.into(), rate: SampleRate::new(rate).expect("a sound needs a sample rate") }
    }
}

/// Plays [`Samples`] from the start.
pub struct SamplesDecoder {
    sound: Samples,
    at: usize,
}

impl Iterator for SamplesDecoder {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        let sample = self.sound.samples.get(self.at).copied();
        self.at += 1;
        sample
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let left = self.sound.samples.len().saturating_sub(self.at);
        (left, Some(left))
    }
}

impl Source for SamplesDecoder {
    fn current_span_len(&self) -> Option<usize> {
        Some(self.sound.samples.len().saturating_sub(self.at))
    }
    fn channels(&self) -> ChannelCount {
        ChannelCount::MIN
    }
    fn sample_rate(&self) -> SampleRate {
        self.sound.rate
    }
    fn total_duration(&self) -> Option<Duration> {
        Some(Duration::from_secs_f64(self.sound.samples.len() as f64 / self.sound.rate.get() as f64))
    }
}

impl Decodable for Samples {
    type Decoder = SamplesDecoder;
    fn decoder(&self) -> SamplesDecoder {
        SamplesDecoder { sound: self.clone(), at: 0 }
    }
}

/// The menus' sounds. Replace any of them with a game's own, or with `None`
/// for silence.
#[derive(Resource, Clone, Debug)]
#[allow(missing_docs)]
pub struct MenuSounds {
    pub select: Option<Handle<Samples>>,
    pub confirm: Option<Handle<Samples>>,
    pub back: Option<Handle<Samples>>,
}

pub(crate) struct AudioPlugin;

impl Plugin for AudioPlugin {
    fn build(&self, app: &mut App) {
        app.add_audio_source::<Samples>().init_resource::<Ducking>();
        let mut samples = app.world_mut().resource_mut::<Assets<Samples>>();
        let menu = MenuSounds {
            select: Some(samples.add(synth::tick())),
            confirm: Some(samples.add(synth::two_notes(660.0, 990.0))),
            back: Some(samples.add(synth::two_notes(880.0, 587.0))),
        };
        app.insert_resource(menu)
            .add_systems(Update, menu_sounds)
            // Between `Update`, where games start sounds, and `PostUpdate`, where Bevy plays them.
            .add_systems(SpawnScene, (fade_loops, first_volume, follow_settings).chain());
        add_rows(app);
    }
}

fn add_rows(app: &mut App) {
    type A = AudioSettings;
    fn volume(label: &str, field: impl Fn(&mut A) -> &mut f32 + Send + Sync + 'static) -> Row<A> {
        Row::slider(label, 0.0..=1.0, 0.05, field)
            .shown_as(|v| if v <= 0.0 { "Muted".into() } else { format!("{:.0}%", v * 100.0) })
    }
    let muted = |s: &A| (s.master <= 0.0).then_some("Master muted");
    app.add_settings_rows(
        Tab::AUDIO,
        [
            volume("Master volume", |s| &mut s.master).help("Everything at once. The others are relative to this."),
            volume("Music", |s| &mut s.music).inactive_when(muted),
            volume("Sound effects", |s| &mut s.effects).help("Includes the sounds of this menu.").inactive_when(muted),
        ],
    );
}

/// Move every loop towards its target.
fn fade_loops(real: Res<Time<Real>>, screen: Res<State<Screen>>, mut loops: Query<&mut Loop>) {
    for mut l in &mut loops {
        let target = match l.screens.is_empty() {
            true => l.target,
            false => f32::from(l.screens.contains(screen.get())),
        };
        if l.now != target || l.target != target {
            // Three time constants: 95% of the way there after `fade` seconds. A long frame,
            // like the first one, doesn't skip the fade.
            let share = if l.fade > 0.0 { 1.0 - (-real.delta_secs().min(0.1) * 3.0 / l.fade).exp() } else { 1.0 };
            l.target = target;
            l.now += (target - l.now) * share;
            if (l.now - target).abs() < 0.001 {
                l.now = target;
            }
        }
    }
}

fn volume(settings: &AudioSettings, ducking: Ducking, mix: &Mix, l: Option<&Loop>) -> f32 {
    let fade = l.map_or(1.0, |l| if l.ducks { l.now * ducking.0.clamp(0.0, 1.0) } else { l.now });
    mix.level * settings.gain(mix.bus) * fade
}

/// Before Bevy starts a sound, so its first moments aren't at full volume.
fn first_volume(
    settings: Res<AudioSettings>,
    ducking: Res<Ducking>,
    mut new: Query<(&Mix, Option<&Loop>, &mut PlaybackSettings), Added<Mix>>,
) {
    for (mix, l, mut playback) in &mut new {
        playback.volume = Volume::Linear(volume(&settings, *ducking, mix, l));
        // Not a required component of `Loop`: `AudioPlayer` requires the same one, and the first in the bundle wins.
        if l.is_some() {
            playback.mode = PlaybackMode::Loop;
        }
    }
}

/// Keep playing sounds at the volume the settings say, and stop them while
/// the game is frozen.
fn follow_settings(
    settings: Res<AudioSettings>,
    ducking: Res<Ducking>,
    menu: Res<Menu>,
    mode: Res<PauseMode>,
    mut sinks: Query<(&Mix, Option<&Loop>, AnyOf<(&mut AudioSink, &mut SpatialAudioSink)>)>,
    mut was_frozen: Local<bool>,
) {
    let frozen = menu.is_paused() && *mode == PauseMode::Freeze;
    // Only when it changes, so a game can also pause a sound itself.
    let switched = std::mem::replace(&mut *was_frozen, frozen) != frozen;
    for (mix, l, (flat, spatial)) in &mut sinks {
        let volume = volume(&settings, *ducking, mix, l);
        let switch = switched && mix.pauses;
        if let Some(mut sink) = flat {
            set(&mut *sink, volume, switch, frozen);
        }
        if let Some(mut sink) = spatial {
            set(&mut *sink, volume, switch, frozen);
        }
    }
}

fn set(sink: &mut impl AudioSinkPlayback, volume: f32, switch: bool, frozen: bool) {
    if (sink.volume().to_linear() - volume).abs() > 0.0005 {
        sink.set_volume(Volume::Linear(volume));
    }
    if switch {
        if frozen { sink.pause() } else { sink.play() }
    }
}

fn menu_sounds(mut commands: Commands, mut messages: MessageReader<UiSound>, sounds: Res<MenuSounds>) {
    // One press can write two of these; one of each a frame is enough.
    let mut played = Vec::new();
    for &message in messages.read() {
        let (handle, level) = match message {
            UiSound::Move | UiSound::Adjust => (&sounds.select, 0.5),
            UiSound::Confirm => (&sounds.confirm, 0.6),
            UiSound::Back => (&sounds.back, 0.55),
        };
        if !played.contains(&handle) {
            played.push(handle);
            if let Some(handle) = handle {
                // Menus are open while the game is paused, so these don't stop then.
                let mix = Mix::new(Bus::Effects, level).pausing(false);
                commands.spawn(sound(handle.clone(), Bus::Effects, level)).insert(mix);
            }
        }
    }
}

/// The menus' sounds, made at startup so there are no files to ship.
mod synth {
    use std::f32::consts::TAU;

    use super::Samples;

    const RATE: u32 = 44_100;

    fn seconds(s: f32) -> usize {
        (s * RATE as f32) as usize
    }

    /// Start from silence, so it doesn't click, and peak at `peak`.
    fn finish(mut samples: Vec<f32>, peak: f32) -> Samples {
        for (i, s) in samples.iter_mut().take(20).enumerate() {
            *s *= i as f32 / 20.0;
        }
        let loudest = samples.iter().fold(0.0f32, |m, s| m.max(s.abs())).max(1e-6);
        Samples::new(samples.into_iter().map(|s| s * peak / loudest).collect::<Vec<_>>(), RATE)
    }

    /// A short, bright tick.
    pub fn tick() -> Samples {
        let samples = (0..seconds(0.06)).map(|i| {
            let t = i as f32 / RATE as f32;
            ((TAU * 1400.0 * t).sin() + 0.3 * (TAU * 2800.0 * t).sin()) * (-t / 0.01).exp()
        });
        finish(samples.collect(), 0.45)
    }

    /// Two quick notes: rising to confirm, falling to go back.
    pub fn two_notes(first: f32, second: f32) -> Samples {
        let note = seconds(0.07);
        let samples = (0..note * 2).map(|i| {
            let t = (i % note) as f32 / RATE as f32;
            let phase = t * if i < note { first } else { second };
            (1.0 - 4.0 * (phase.fract() - 0.5).abs()) * (-t / 0.03).exp()
        });
        finish(samples.collect(), 0.5)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn volumes_multiply_and_survive_a_broken_file() {
        let s = AudioSettings { master: 0.5, music: 1.0, effects: 0.0, voice: f32::NAN };
        assert_eq!(s.gain(Bus::Music), 0.25);
        assert_eq!(s.gain(Bus::Effects), 0.0);
        assert_eq!(s.gain(Bus::Voice), 0.25);
        assert_eq!(AudioSettings { master: 40.0, ..s }.gain(Bus::Music), 1.0);
    }

    #[test]
    fn loops_fade_between_screens() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::state::app::StatesPlugin)).init_state::<Screen>();
        app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(Duration::from_millis(100)));
        app.add_systems(PostUpdate, fade_loops);
        let menu = app.world_mut().spawn(Loop::during([Screen::Menu, Screen::Lobby])).id();
        let game = app.world_mut().spawn(Loop::during([Screen::Playing])).id();
        let now = |app: &App, e| app.world().get::<Loop>(e).unwrap().now;
        for _ in 0..40 {
            app.update();
        }
        assert_eq!((now(&app, menu), now(&app, game)), (1.0, 0.0));
        app.world_mut().resource_mut::<NextState<Screen>>().set(Screen::Playing);
        for _ in 0..5 {
            app.update();
        }
        // Half a second in, both are heard.
        assert!((0.1..0.9).contains(&now(&app, menu)) && (0.1..0.9).contains(&now(&app, game)));
        for _ in 0..40 {
            app.update();
        }
        assert_eq!((now(&app, menu), now(&app, game)), (0.0, 1.0));
    }

    #[test]
    fn menu_sounds_are_short_and_do_not_clip() {
        for sound in [synth::tick(), synth::two_notes(660.0, 990.0)] {
            assert!(sound.decoder().total_duration().unwrap() < Duration::from_millis(200));
            assert!(sound.decoder().all(|s| s.abs() <= 0.5));
            assert_eq!(sound.decoder().next(), Some(0.0));
        }
    }
}
