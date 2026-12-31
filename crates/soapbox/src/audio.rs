//! Sound: volumes the player can set, loops that fade between screens, and
//! the menus' own sounds.
//!
//! It plays through [`bevy_seedling`], not through Bevy's own audio. Give a
//! `SamplePlayer` a [`Mix`] and its volume follows the player's settings, also
//! while it plays:
//!
//! ```no_run
//! # use soapbox::prelude::*;
//! fn start(mut commands: Commands, assets: Res<AssetServer>) {
//!     // Music for the menu that fades out when a game starts.
//!     commands.spawn((
//!         SamplePlayer::new(assets.load("menu.ogg")),
//!         Mix::new(Bus::Music, 0.7),
//!         Loop::during([Screen::Menu, Screen::Lobby]),
//!     ));
//! }
//!
//! fn shoot(mut commands: Commands, assets: Res<AssetServer>) {
//!     commands.spawn(sound(assets.load("shot.ogg"), Bus::Effects, 0.9));
//! }
//! ```
//!
//! A sound that comes from a place gets an [`Emitter`] as well. In a building
//! that has [`Areas`](crate::areas::Areas), it goes around corners and is muffled
//! by shut doors and walls.

use std::num::{NonZeroU32, NonZeroUsize};
use std::ops::Range;
use std::sync::atomic::{AtomicU32, Ordering};

use bevy::prelude::*;
use bevy::settings::{ReflectSettingsGroup, SettingsGroup};
use bevy_seedling::context::SampleRate;
use bevy_seedling::firewheel::sample_resource::{SampleResource, SampleResourceInfo};
use bevy_seedling::prelude::*;
pub use bevy_seedling::prelude::{AudioSample, OnComplete, PlaybackSettings, RepeatMode, SamplePlayer};

use crate::Screen;
use crate::client::{AppClientExt, Menu, PauseMode, Row, Tab, UiSound};
use crate::synth;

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
pub fn sound(sound: Handle<AudioSample>, bus: Bus, level: f32) -> impl Bundle {
    (SamplePlayer::new(sound), Mix::new(bus, level))
}

/// A sound made by the program rather than read from a file: one channel of
/// samples between -1 and 1, and how many of them there are in a second.
///
/// # Panics
///
/// If `rate` is 0.
pub fn samples(samples: impl Into<Vec<f32>>, rate: u32) -> AudioSample {
    let rate = NonZeroU32::new(rate).expect("a sound needs a sample rate");
    AudioSample::new(Made { samples: samples.into(), rate, device: &DEVICE_RATE }, rate)
}

/// The sample rate of the sound device. The engine plays samples as if they had it.
static DEVICE_RATE: AtomicU32 = AtomicU32::new(48_000);

fn follow_device(rate: Option<Res<SampleRate>>) {
    if let Some(rate) = rate {
        DEVICE_RATE.store(rate.get().get(), Ordering::Relaxed);
    }
}

/// Samples that sound the same on every device.
struct Made {
    samples: Vec<f32>,
    rate: NonZeroU32,
    device: &'static AtomicU32,
}

impl Made {
    /// How many of its samples pass in one of the device's.
    fn step(&self) -> f64 {
        f64::from(self.rate.get()) / f64::from(self.device.load(Ordering::Relaxed).max(1))
    }
}

impl SampleResourceInfo for Made {
    fn num_channels(&self) -> NonZeroUsize {
        NonZeroUsize::MIN
    }

    fn len_frames(&self) -> u64 {
        (self.samples.len() as f64 / self.step()) as u64
    }
}

impl SampleResource for Made {
    fn fill_buffers(&self, out: &mut [&mut [f32]], range: Range<usize>, start: u64) -> usize {
        let (step, left) = (self.step(), self.len_frames().saturating_sub(start) as usize);
        let count = range.len().min(left);
        let Some(out) = out.first_mut() else { return 0 };
        for (i, sample) in out[range][..count].iter_mut().enumerate() {
            let at = (start + i as u64) as f64 * step;
            let before = self.samples.get(at as usize).copied().unwrap_or(0.0);
            let after = self.samples.get(at as usize + 1).copied().unwrap_or(before);
            *sample = before.lerp(after, at.fract() as f32);
        }
        count
    }
}

#[cfg(feature = "3d")]
pub use placed::{Ears, Emitter, Hum};
#[cfg(all(feature = "3d", feature = "voice-chat"))]
pub(crate) use placed::{Echo, Placed};

/// The menus' sounds. Replace any of them with a game's own, or with `None`
/// for silence.
#[derive(Resource, Clone, Debug)]
#[allow(missing_docs)]
pub struct MenuSounds {
    pub select: Option<Handle<AudioSample>>,
    pub confirm: Option<Handle<AudioSample>>,
    pub back: Option<Handle<AudioSample>>,
}

pub(crate) struct AudioPlugin;

impl Plugin for AudioPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((SeedlingPlugins, device::plugin, parts));
        add_rows(app);
    }

    fn finish(&self, app: &mut App) {
        device::keep_playing_without(app);
    }
}

/// Everything besides the sound device and the settings page.
fn parts(app: &mut App) {
    app.init_resource::<Ducking>();
    #[cfg(feature = "3d")]
    placed::plugin(app);
    #[cfg(feature = "voice-chat")]
    crate::multiplayer::play_voices(app);
    let mut samples = app.world_mut().resource_mut::<Assets<AudioSample>>();
    let menu = MenuSounds {
        select: Some(samples.add(synth::tick())),
        confirm: Some(samples.add(synth::two_notes(660.0, 990.0))),
        back: Some(samples.add(synth::two_notes(880.0, 587.0))),
    };
    app.insert_resource(menu)
        .add_systems(Update, menu_sounds)
        .add_systems(First, follow_device)
        .add_systems(PostUpdate, (fade_loops, repeat_loops))
        // Once a new sound has its own volume, and before it is heard.
        .add_systems(Last, follow_settings.after(SeedlingSystems::Pool).before(SeedlingSystems::Queue));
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

/// A [`Loop`] repeats, whatever its player says.
fn repeat_loops(new: Query<(Entity, &SamplePlayer), (With<Loop>, Changed<SamplePlayer>)>, mut commands: Commands) {
    for (entity, player) in &new {
        if player.repeat_mode != RepeatMode::RepeatEndlessly {
            commands.entity(entity).insert(player.clone().looping());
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
    mut playing: Query<(&Mix, Option<&Loop>, &SampleEffects, &mut PlaybackSettings)>,
    mut volumes: Query<&mut VolumeNode>,
    mut was_frozen: Local<bool>,
) {
    let frozen = menu.is_paused() && *mode == PauseMode::Freeze;
    // Only when it changes, so a game can also pause a sound itself.
    let switched = std::mem::replace(&mut *was_frozen, frozen) != frozen;
    for (mix, l, effects, mut playback) in &mut playing {
        // Not `get_effect_mut`: in 0.9 it finds nothing when a sound has several effects.
        if let Some(mut node) = volumes.iter_effects_mut(effects).matched().next() {
            let volume = Volume::Linear(volume(&settings, *ducking, mix, l));
            if node.volume != volume {
                node.volume = volume;
            }
        }
        if switched && mix.pauses {
            if frozen { playback.pause() } else { playback.play() }
        }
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

/// A game goes on without a sound device, and without one that was unplugged.
mod device {
    use std::num::NonZeroU32;
    use std::sync::OnceLock;
    use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

    use audioadapter_buffers::direct::InterleavedSlice;
    use bevy::ecs::error::{BevyError, ErrorContext, ErrorHandler, FallbackErrorHandler};
    use bevy::platform::cell::SyncCell;
    use bevy::prelude::*;
    use bevy::time::common_conditions::on_real_timer;
    use bevy_seedling::SeedlingSystems;
    use bevy_seedling::context::{AudioContext, SampleRate};
    use bevy_seedling::firewheel::ActivateInfo;
    use bevy_seedling::firewheel::backend::BackendProcessInfo;
    use bevy_seedling::firewheel::cpal::StartStreamError;
    use bevy_seedling::firewheel::node::StreamStatus;
    use bevy_seedling::firewheel::processor::FirewheelProcessor;
    use bevy_seedling::platform::{RestartAudioStream, initialize_stream};
    use bevy_seedling::prelude::SeedlingStartupSystems;

    use crate::synth::RATE;

    /// Set when a device couldn't be used, until it is tried again.
    static GONE: AtomicBool = AtomicBool::new(false);
    /// What else happens with errors.
    static OTHERS: OnceLock<ErrorHandler> = OnceLock::new();

    pub fn plugin(app: &mut App) {
        app.add_systems(PostStartup, start_without.after(SeedlingStartupSystems::StreamInitialization));
        app.add_systems(Update, try_again.run_if(on_real_timer(std::time::Duration::from_secs(3))));
        app.add_systems(Last, stand_in.after(SeedlingSystems::PollStream));
    }

    /// The engine reports a missing device as an error, which would end the game.
    pub fn keep_playing_without(app: &mut App) {
        let others = app.world().get_resource::<FallbackErrorHandler>().copied().unwrap_or_default().0;
        if OTHERS.set(others).is_ok() || !std::ptr::fn_addr_eq(others, handle as ErrorHandler) {
            app.insert_resource(FallbackErrorHandler(handle));
        }
    }

    fn handle(error: BevyError, context: ErrorContext) {
        if let Some(error) = error.downcast_ref::<StartStreamError>() {
            debug!("no sound for now: {error}");
            if !GONE.swap(true, Relaxed) {
                static SAID: AtomicBool = AtomicBool::new(false);
                if !SAID.swap(true, Relaxed) {
                    warn!("no sound until there is a device for it: {error}");
                }
            }
            return;
        }
        OTHERS.get().copied().unwrap_or(FallbackErrorHandler::default().0)(error, context);
    }

    /// The rest of the engine waits for a device before it connects anything or
    /// reads a file, so it is told that there is one. The real one says its own rate.
    fn start_without(commands: Commands) {
        if GONE.load(Relaxed) {
            initialize_stream(SampleRate::new(NonZeroU32::new(RATE).expect("not 0")), commands);
        }
    }

    fn try_again(mut commands: Commands) {
        if GONE.swap(false, Relaxed) {
            commands.remove_resource::<StandIn>();
            commands.trigger(RestartAudioStream);
        }
    }

    /// Takes the sound while there is no device. Otherwise all of it would wait
    /// for one, and no sound would ever end.
    #[derive(Resource)]
    struct StandIn(SyncCell<FirewheelProcessor>);

    const BLOCK: usize = 512;

    fn stand_in(
        silence: Option<ResMut<StandIn>>,
        rate: Option<Res<SampleRate>>,
        mut context: ResMut<AudioContext>,
        time: Res<Time<Real>>,
        mut commands: Commands,
    ) {
        let (true, Some(rate)) = (GONE.load(Relaxed), rate) else { return };
        let rate = rate.get();
        let Some(mut silence) = silence else {
            let info = ActivateInfo {
                sample_rate: rate,
                max_block_frames: NonZeroU32::new(BLOCK as u32).expect("not 0"),
                num_stream_in_channels: 0,
                num_stream_out_channels: 2,
                input_to_output_latency_seconds: 0.0,
            };
            // The last device can take a moment to let go. Then the next frame does it.
            if let Ok(processor) = context.with(move |context| context.activate(info)) {
                commands.insert_resource(StandIn(SyncCell::new(processor)));
            }
            return;
        };
        let frames = (time.delta_secs().min(0.25) * rate.get() as f32) as usize;
        for _ in 0..frames.div_ceil(BLOCK) {
            let mut nowhere = [0.0_f32; BLOCK * 2];
            let input = InterleavedSlice::new(&[0.0_f32; 0], 0, BLOCK).expect("no channels");
            let mut output = InterleavedSlice::new_mut(&mut nowhere, 2, BLOCK).expect("two channels");
            let info = BackendProcessInfo {
                frames: BLOCK,
                process_timestamp: None,
                duration_since_stream_start: time.elapsed(),
                input_stream_status: StreamStatus::empty(),
                output_stream_status: StreamStatus::empty(),
                dropped_frames: 0,
                process_to_playback_delay: None,
            };
            silence.0.get().process(&input, &mut output, info);
        }
    }

    #[cfg(all(test, feature = "3d"))]
    mod tests {
        use super::super::*;
        use super::*;

        #[test]
        fn sounds_end_without_a_device() {
            let mut app = App::new();
            app.add_plugins((MinimalPlugins, AssetPlugin::default(), TransformPlugin));
            app.add_plugins(bevy::state::app::StatesPlugin).init_state::<Screen>();
            app.add_plugins((bevy_seedling::SeedlingCorePlugin, plugin));
            app.init_resource::<AudioSettings>().init_resource::<Menu>().init_resource::<PauseMode>();
            app.add_message::<UiSound>().add_plugins(parts);
            GONE.store(true, Relaxed);
            app.finish();
            app.cleanup();
            app.update();
            let short = samples(vec![0.1; 4_000], 48_000);
            let short = app.world_mut().resource_mut::<Assets<AudioSample>>().add(short);
            let playing = app.world_mut().spawn(sound(short, Bus::Effects, 1.0)).id();
            let start = std::time::Instant::now();
            while app.world().get_entity(playing).is_ok() {
                assert!(start.elapsed().as_secs_f32() < 2.0, "it never ends");
                app.update();
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            assert!(start.elapsed().as_secs_f32() > 0.05, "it takes as long as it should");
        }
    }
}

/// Sounds that come from somewhere.
#[cfg(feature = "3d")]
mod placed {
    use bevy::prelude::*;
    use bevy_seedling::firewheel::core::dsp::distance_attenuation::DistanceAttenuation;
    use bevy_seedling::pool::PoolSize;
    use bevy_seedling::prelude::*;

    use super::{Bus, Mix};
    use crate::areas::{Areas, Heard, both};
    use crate::scene::MainCamera;

    /// The highest and the lowest that a sound keeps when it is muffled, in hertz.
    const CLEAR: f32 = 20_480.0;
    const DULL: f32 = 220.0;

    /// Sounds and voices that come from where this is, for the [`MainCamera`].
    /// Put it on the entity of a sound, with a `Transform`.
    ///
    /// Below an entity with [`Areas`], sounds go through its doors.
    #[derive(Component, Clone, Copy, Debug, PartialEq)]
    #[require(Transform, InPlace)]
    pub struct Emitter {
        /// So close it is at its own loudness, in metres. Twice as far away it
        /// is half as loud.
        pub reach: f32,
        /// How dull it is before it goes anywhere, from 0 to 1: under water, or
        /// inside a machine.
        pub muffled: f32,
        /// How much of it echoes, from 0 to 1.
        pub echo: f32,
    }

    impl Default for Emitter {
        fn default() -> Self {
            Self { reach: 1.0, muffled: 0.0, echo: 0.25 }
        }
    }

    /// A sound that goes on while something runs: a machine, wind, a leak. Set
    /// how loud and how fast it is as often as you like; it follows smoothly,
    /// and takes nothing while it is silent.
    ///
    /// It comes from the [`Emitter`] on the same entity, or from everywhere.
    #[derive(Component, Clone, Debug)]
    #[require(Transform, Visibility)]
    pub struct Hum {
        /// Repeats without a pause, so it should have no seam.
        pub sound: Handle<AudioSample>,
        /// Which volume setting it follows.
        pub bus: Bus,
        /// From 0, silent.
        pub level: f32,
        /// 1 is as recorded, and 2 is twice as fast and an octave higher.
        pub speed: f32,
        now: (f32, f32),
        playing: Option<Entity>,
    }

    impl Hum {
        /// Silent until it is [`set`](Self::set).
        pub fn new(sound: Handle<AudioSample>, bus: Bus) -> Self {
            Self { sound, bus, level: 0.0, speed: 1.0, now: (0.0, 1.0), playing: None }
        }

        /// How loud and how fast it should be from now on.
        pub fn set(&mut self, level: f32, speed: f32) {
            (self.level, self.speed) = (level, speed);
        }
    }

    /// Below this, nobody hears it.
    const SILENT: f32 = 0.002;

    fn hum(
        mut hums: Query<(Entity, &mut Hum, Option<&Emitter>)>,
        mut playing: Query<(&mut Mix, &mut PlaybackSettings, Option<&mut Emitter>), Without<Hum>>,
        time: Res<Time>,
        mut commands: Commands,
    ) {
        let share = 1.0 - (-time.delta_secs() * 7.0).exp();
        for (entity, mut hum, emitter) in &mut hums {
            let hum = hum.bypass_change_detection();
            let finite = |x: f32, or: f32| if x.is_finite() { x } else { or };
            let to = (finite(hum.level, 0.0).max(0.0), finite(hum.speed, 1.0).clamp(0.05, 8.0));
            hum.now.0 += (to.0 - hum.now.0) * share;
            hum.now.1 += (to.1 - hum.now.1) * share;
            let heard = to.0.max(hum.now.0) > SILENT;
            match hum.playing {
                None if heard => {
                    let once = (SamplePlayer::new(hum.sound.clone()).looping(), Mix::new(hum.bus, hum.now.0));
                    let settings = PlaybackSettings::default().with_speed(f64::from(hum.now.1));
                    let mut child = commands.spawn((once, settings, ChildOf(entity)));
                    if let Some(emitter) = emitter {
                        child.insert(*emitter);
                    }
                    hum.playing = Some(child.id());
                }
                Some(child) if !heard => {
                    commands.entity(child).try_despawn();
                    hum.playing = None;
                }
                Some(child) => {
                    let Ok((mut mix, mut settings, at)) = playing.get_mut(child) else {
                        // Something else ended it, such as a more important sound.
                        hum.playing = None;
                        continue;
                    };
                    mix.level = hum.now.0;
                    // Each change is a message to the sound thread.
                    if (settings.speed as f32 - hum.now.1).abs() > 0.002 {
                        settings.speed = f64::from(hum.now.1);
                    }
                    if let (Some(mut at), Some(emitter)) = (at, emitter) {
                        at.set_if_neq(*emitter);
                    }
                }
                None => {}
            }
        }
    }

    /// The samplers that such sounds are played with.
    #[derive(PoolLabel, Clone, Debug, Default, PartialEq, Eq, Hash)]
    pub struct InPlace;

    /// What everything sounds like to the player.
    #[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
    pub struct Ears {
        /// How dull everything is, from 0 to 1: under water, or in a helmet.
        pub muffled: f32,
    }

    /// The echo that every sound can go to.
    #[derive(Resource, Clone, Copy)]
    pub(crate) struct Echo(pub Entity);

    /// What makes a voice come from an [`Emitter`]: the volume, the place and
    /// the echo that it goes through, for [`place`] to set.
    #[derive(Component, Clone, Copy)]
    #[cfg_attr(not(feature = "voice-chat"), allow(dead_code))]
    pub(crate) struct Placed {
        pub from: Entity,
        pub place: Entity,
        pub echo: Entity,
    }

    pub(super) fn plugin(app: &mut App) {
        app.init_resource::<Ears>()
            .add_systems(PostUpdate, hum.before(TransformSystems::Propagate))
            .add_systems(PreStartup, build.after(SeedlingStartupSystems::GraphSetup))
            .add_systems(Last, (place, echo).after(SeedlingSystems::Pool).before(SeedlingSystems::Queue));
    }

    fn build(mut commands: Commands) {
        let echo = commands.spawn(FreeverbNode { room_size: 0.3, damping: 0.6, width: 0.8, ..default() }).id();
        commands.entity(echo).connect(SoundEffectsBus);
        commands.insert_resource(Echo(echo));
        commands
            .spawn((
                SamplerPool(InPlace),
                // More than by default, because machines keep theirs.
                PoolSize(8..=64),
                sample_effects![
                    VolumeNode::default(),
                    SpatialBasicNode::default(),
                    SendNode::new(Volume::Linear(0.0), echo),
                ],
            ))
            .connect(SoundEffectsBus);
    }

    /// Between two places in the world, of which each can be in a building.
    pub(super) fn heard<'a>(
        buildings: impl Iterator<Item = (&'a Areas, &'a GlobalTransform)>,
        ears: Vec3,
        source: Vec3,
    ) -> Heard {
        let straight = Heard {
            towards: (source - ears).normalize_or_zero(),
            distance: ears.distance(source),
            gain: 1.0,
            muffled: 0.0,
        };
        // Out of the one and into the other, if they aren't the same.
        buildings.fold(straight, |heard, (areas, at)| {
            let inside = at.affine().inverse();
            let (from, to) = (inside.transform_point3(ears), inside.transform_point3(source));
            if areas.at(from).is_none() && areas.at(to).is_none() {
                return heard;
            }
            let part = areas.heard_from(from, to);
            // It comes from where it enters the building that the ears are in.
            let turn = areas.at(from).is_some() || heard == straight;
            Heard {
                towards: if turn { at.rotation() * part.towards } else { heard.towards },
                distance: heard.distance.max(part.distance),
                gain: heard.gain * part.gain,
                muffled: both(heard.muffled, part.muffled),
            }
        })
    }

    /// What a voice or a sound goes through to sound like that.
    pub(super) fn set(node: &mut Mut<SpatialBasicNode>, heard: Heard, turned: Quat, emitter: &Emitter, ears: &Ears) {
        let offset = turned.inverse() * heard.towards * heard.distance;
        let muffled = both(both(heard.muffled, emitter.muffled), ears.muffled);
        let next = SpatialBasicNode {
            volume: Volume::Linear(heard.gain),
            offset: offset.into(),
            muffle_cutoff_hz: CLEAR * (DULL / CLEAR).powf(muffled),
            distance_attenuation: DistanceAttenuation {
                reference_distance: emitter.reach.max(0.01),
                ..node.distance_attenuation
            },
            ..**node
        };
        node.set_if_neq(next);
    }

    fn place(
        cameras: Query<&GlobalTransform, With<MainCamera>>,
        buildings: Query<(&Areas, &GlobalTransform)>,
        emitters: Query<(&Emitter, &GlobalTransform)>,
        playing: Query<(Entity, &SampleEffects), With<Emitter>>,
        voices: Query<&Placed>,
        ears: Res<Ears>,
        mut places: Query<&mut SpatialBasicNode>,
        mut sends: Query<&mut SendNode>,
        mut volumes: Query<&mut VolumeNode>,
    ) {
        let Some(camera) = cameras.iter().next() else { return };
        let hears = |at: &GlobalTransform| heard(buildings.iter(), camera.translation(), at.translation());
        for (entity, effects) in &playing {
            let Ok((emitter, at)) = emitters.get(entity) else { continue };
            let heard = hears(at);
            if let Some(mut node) = places.iter_effects_mut(effects).matched().next() {
                set(&mut node, heard, camera.rotation(), emitter, &ears);
            }
            if let Some(mut send) = sends.iter_effects_mut(effects).matched().next() {
                // Already placed, so that it is as quiet as the sound itself.
                let volume = Volume::Linear(emitter.echo);
                if send.send_volume != volume {
                    send.send_volume = volume;
                }
            }
        }
        for voice in &voices {
            let Ok((emitter, at)) = emitters.get(voice.from) else { continue };
            if let Ok(mut node) = places.get_mut(voice.place) {
                set(&mut node, hears(at), camera.rotation(), emitter, &ears);
            }
            if let Ok(mut node) = volumes.get_mut(voice.echo) {
                let volume = Volume::Linear(emitter.echo);
                if node.volume != volume {
                    node.volume = volume;
                }
            }
        }
    }

    /// Echoes as large as the room that the player is in.
    fn echo(
        echo: Res<Echo>,
        cameras: Query<&GlobalTransform, With<MainCamera>>,
        buildings: Query<(&Areas, &GlobalTransform)>,
        mut nodes: Query<&mut FreeverbNode>,
    ) {
        let (Some(camera), Ok(mut node)) = (cameras.iter().next(), nodes.get_mut(echo.0)) else { return };
        let room = buildings.iter().find_map(|(areas, at)| {
            let area = areas.at(at.affine().inverse().transform_point3(camera.translation()))?;
            Some(areas.areas[area].volume())
        });
        // A small cabin is hardly there, and outside it goes on and on.
        let size = room.map_or(0.9, |volume| (volume.cbrt() / 12.0).clamp(0.05, 0.9));
        if (node.room_size - size).abs() > 0.001 {
            node.room_size = size;
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn made_sounds_keep_their_pitch_on_every_device() {
        let wave = |i: f32| (i / 44_100.0 * 440.0 * std::f32::consts::TAU).sin();
        for device in [44_100, 48_000, 96_000] {
            let made = Made {
                samples: (0..44_100).map(|i| wave(i as f32)).collect(),
                rate: NonZeroU32::new(44_100).unwrap(),
                device: Box::leak(Box::new(AtomicU32::new(device))),
            };
            assert!(made.len_frames().abs_diff(u64::from(device)) <= 1, "it takes a second");
            // In two parts, as the engine does it.
            let mut out = vec![0.0; device as usize + 100];
            let half = device as usize / 2;
            let first = made.fill_buffers(&mut [&mut out], 0..half, 0);
            let rest = made.fill_buffers(&mut [&mut out], half..device as usize + 100, half as u64);
            assert!((first + rest).abs_diff(device as usize) <= 1);
            for (i, sample) in out[..first + rest - 2].iter().enumerate() {
                let right = wave(i as f32 * 44_100.0 / device as f32);
                assert!((sample - right).abs() < 0.01, "{sample} is not {right} at {i} of {device}");
            }
        }
    }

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
        app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(std::time::Duration::from_millis(100)));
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

    /// The whole graph, played into memory instead of to a sound device.
    #[cfg(feature = "3d")]
    pub(crate) mod rendered {
        use audioadapter_buffers::direct::InterleavedSlice;
        use bevy_seedling::context::SampleRate;
        use bevy_seedling::firewheel::node::StreamStatus;
        use bevy_seedling::firewheel::processor::FirewheelProcessor;
        use bevy_seedling::firewheel::{ActivateInfo, backend::BackendProcessInfo};
        use bevy_seedling::platform::initialize_stream;

        use super::super::*;
        use crate::areas::{Area, Areas, Opening};
        use crate::scene::MainCamera;

        pub const RATE: u32 = 48_000;
        /// Of one frame of the game, at 60 a second.
        pub const FRAME: usize = 800;

        pub struct Heard {
            pub app: App,
            processor: FirewheelProcessor,
        }

        impl Heard {
            pub fn new() -> Self {
                let mut app = App::new();
                app.add_plugins((MinimalPlugins, AssetPlugin::default(), TransformPlugin));
                app.add_plugins(bevy::state::app::StatesPlugin).init_state::<Screen>();
                app.add_plugins(bevy_seedling::SeedlingCorePlugin);
                let frame = std::time::Duration::from_secs_f64(FRAME as f64 / RATE as f64);
                app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(frame));
                app.insert_resource(bevy_seedling::node::DiffRate(std::time::Duration::ZERO));
                app.insert_resource(AudioSettings { master: 1.0, effects: 1.0, ..default() })
                    .init_resource::<Menu>()
                    .init_resource::<PauseMode>()
                    .add_message::<UiSound>()
                    .add_plugins(parts);
                app.finish();
                app.cleanup();
                // As a device would do it, before the first frame ends.
                let rate = NonZeroU32::new(RATE).unwrap();
                let start = move |commands: Commands| initialize_stream(SampleRate::new(rate), commands);
                app.add_systems(PostStartup, start);
                // Which makes the graph.
                app.update();
                let processor = app.world_mut().resource_mut::<AudioContext>().with(move |context| {
                    let info = ActivateInfo {
                        sample_rate: rate,
                        max_block_frames: NonZeroU32::new(FRAME as u32).unwrap(),
                        num_stream_in_channels: 0,
                        num_stream_out_channels: 2,
                        input_to_output_latency_seconds: 0.0,
                    };
                    context.activate(info).unwrap()
                });
                app.world_mut().spawn((MainCamera, Transform::default()));
                Self { app, processor }
            }

            /// Some frames of the game, and the sound of each ear in them.
            pub fn play(&mut self, frames: usize) -> [Vec<f32>; 2] {
                let mut ears = [Vec::new(), Vec::new()];
                for _ in 0..frames {
                    self.app.update();
                    let mut out = [0.0_f32; FRAME * 2];
                    let input = InterleavedSlice::new(&[0.0_f32; 0], 0, FRAME).unwrap();
                    let mut output = InterleavedSlice::new_mut(&mut out, 2, FRAME).unwrap();
                    self.processor.process(
                        &input,
                        &mut output,
                        BackendProcessInfo {
                            frames: FRAME,
                            process_timestamp: None,
                            duration_since_stream_start: std::time::Duration::ZERO,
                            input_stream_status: StreamStatus::empty(),
                            output_stream_status: StreamStatus::empty(),
                            dropped_frames: 0,
                            process_to_playback_delay: None,
                        },
                    );
                    for both in out.chunks(2) {
                        ears[0].push(both[0]);
                        ears[1].push(both[1]);
                    }
                }
                ears
            }

            /// A second of a tone that comes from there, once it plays evenly.
            fn tone(&mut self, hertz: f32, from: Vec3, emitter: Emitter) -> [f32; 2] {
                let wave = (0..RATE).map(|i| (i as f32 / RATE as f32 * hertz * std::f32::consts::TAU).sin() * 0.3);
                let made = samples(wave.collect::<Vec<_>>(), RATE);
                let made = self.app.world_mut().resource_mut::<Assets<AudioSample>>().add(made);
                let playing = (sound(made, Bus::Effects, 1.0), emitter, Transform::from_translation(from));
                let playing = self.app.world_mut().spawn(playing).id();
                self.play(15);
                let heard = self.play(20).map(|ear| loudness(&ear));
                self.app.world_mut().despawn(playing);
                self.play(15);
                heard
            }
        }

        pub fn loudness(sound: &[f32]) -> f32 {
            (sound.iter().map(|s| s * s).sum::<f32>() / sound.len() as f32).sqrt()
        }

        const DRY: Emitter = Emitter { reach: 1.0, muffled: 0.0, echo: 0.0 };

        #[test]
        fn a_sound_is_louder_on_its_side_and_quieter_far_away() {
            let mut heard = Heard::new();
            let [left, right] = heard.tone(440.0, Vec3::new(3.0, 0.0, 0.0), DRY);
            assert!(right > left * 1.3 && left > 0.0, "{left} {right}");
            let far = heard.tone(440.0, Vec3::new(12.0, 0.0, 0.0), DRY)[1];
            assert!(far < right / 2.0 && far > 0.0, "{far} {right}");
        }

        #[test]
        fn a_shut_door_takes_the_high_notes_first() {
            let mut heard = Heard::new();
            let room = |x: f32| {
                Area(vec![bevy::shape::Aabb3d::from_min_max(Vec3::new(x, -1.0, -2.0), Vec3::new(x + 4.0, 1.0, 2.0))])
            };
            let door = Opening {
                at: bevy::shape::Aabb3d::from_min_max(Vec3::new(1.9, -1.0, -0.5), Vec3::new(2.1, 1.0, 0.5)),
                between: [Some(0), Some(1)],
                open: 1.0,
                glass: false,
            };
            let areas = Areas { areas: vec![room(-2.0), room(2.0)], openings: vec![door] };
            let building = heard.app.world_mut().spawn((areas, Transform::default())).id();
            let from = Vec3::new(4.0, 0.0, 0.0);
            let open = [150.0, 4000.0].map(|hertz| heard.tone(hertz, from, DRY)[1]);
            heard.app.world_mut().get_mut::<Areas>(building).unwrap().openings[0].open = 0.0;
            let shut = [150.0, 4000.0].map(|hertz| heard.tone(hertz, from, DRY)[1]);
            let left = [shut[0] / open[0], shut[1] / open[1]];
            assert!(left[0] < 0.4 && left[0] > 0.02, "{left:?}");
            assert!(left[1] < left[0] / 3.0, "{left:?}");
        }

        #[test]
        fn an_echo_goes_on_after_the_sound() {
            let mut heard = Heard::new();
            let after = |heard: &mut Heard, echo| {
                let click = samples(vec![0.8; 200], RATE);
                let click = heard.app.world_mut().resource_mut::<Assets<AudioSample>>().add(click);
                heard.app.world_mut().spawn((sound(click, Bus::Effects, 1.0), Emitter { echo, ..DRY }));
                heard.play(12);
                loudness(&heard.play(6)[0])
            };
            let dry = after(&mut heard, 0.0);
            let wet = after(&mut heard, 0.5);
            assert!(wet > dry * 5.0 && wet > 1e-5, "{dry} {wet}");
        }

        #[test]
        fn the_settings_and_a_pause_stop_it() {
            let mut heard = Heard::new();
            let playing = heard.tone(440.0, Vec3::ZERO, DRY)[0];
            heard.app.world_mut().resource_mut::<AudioSettings>().effects = 0.5;
            let half = heard.tone(440.0, Vec3::ZERO, DRY)[0];
            assert!((half / playing - 0.25).abs() < 0.3 && half < playing * 0.8, "{half} {playing}");
            heard.app.world_mut().resource_mut::<AudioSettings>().master = 0.0;
            assert_eq!(heard.tone(440.0, Vec3::ZERO, DRY), [0.0, 0.0]);
        }

        #[test]
        fn a_machine_starts_changes_and_stops() {
            let mut heard = Heard::new();
            let tone = samples((0..RATE).map(|i| (i as f32 * 0.05).sin() * 0.5).collect::<Vec<_>>(), RATE);
            let tone = heard.app.world_mut().resource_mut::<Assets<AudioSample>>().add(tone);
            let machine = heard.app.world_mut().spawn((Hum::new(tone, Bus::Effects), DRY)).id();
            let set = |heard: &mut Heard, level, speed| {
                heard.app.world_mut().get_mut::<Hum>(machine).unwrap().set(level, speed);
                heard.play(90);
                let now = heard.play(20);
                let ups = now[0].windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count();
                let sounds = heard.app.world_mut().query::<&SamplePlayer>().iter(heard.app.world()).count();
                (loudness(&now[0]), ups, sounds)
            };
            assert_eq!(set(&mut heard, 0.0, 1.0), (0.0, 0, 0));
            let (loud, ups, sounds) = set(&mut heard, 1.0, 1.0);
            assert!(loud > 0.1 && sounds == 1, "{loud} {sounds}");
            let (quieter, faster, _) = set(&mut heard, 0.3, 2.0);
            assert!(quieter < loud * 0.6 && quieter > 0.0, "{quieter} {loud}");
            assert!((faster as f32 / ups as f32 - 2.0).abs() < 0.05, "{ups} {faster}");
            assert_eq!(set(&mut heard, 0.0, 1.0), (0.0, 0, 0));
        }

        #[test]
        fn a_loop_plays_again_and_again() {
            let mut heard = Heard::new();
            let short = samples((0..4800).map(|i| (i as f32 * 0.05).sin() * 0.5).collect::<Vec<_>>(), RATE);
            let short = heard.app.world_mut().resource_mut::<Assets<AudioSample>>().add(short);
            let mix = Mix::new(Bus::Effects, 1.0);
            heard.app.world_mut().spawn((SamplePlayer::new(short), Loop::during([Screen::Menu]), mix));
            heard.play(200);
            assert!(loudness(&heard.play(20)[0]) > 0.05);
        }
    }
}
