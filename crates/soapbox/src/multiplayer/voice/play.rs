//! Playing the others' voices.

use std::sync::{Arc, Mutex, PoisonError};

use bevy::prelude::*;
use bevy_seedling::firewheel::channel_config::{ChannelConfig, ChannelCount};
use bevy_seedling::firewheel::diff::{Diff, EventQueue, Patch, PatchError, PathBuilder};
use bevy_seedling::firewheel::event::ParamData;
use bevy_seedling::firewheel::node::{
    AudioNode, AudioNodeInfo, AudioNodeProcessor, ConstructProcessorContext, EmptyConfig, NodeError, ProcBuffers,
    ProcExtra, ProcInfo, ProcessStatus,
};
use bevy_seedling::prelude::*;
use lightyear::prelude::Controlled;
use ringbuf::HeapCons;
use ringbuf::traits::Consumer;

use super::buffer::{Buffer, PIECE};
use super::{Mouth, Speaking};
use crate::audio::{AudioSettings, Bus, Ducking};

/// Where someone's voice comes out of the network. It never ends, and is
/// silent while they are.
#[derive(Component, Clone)]
struct VoiceNode {
    /// Only until the sound thread has it, which never waits for anything.
    samples: Arc<Mutex<Option<HeapCons<f32>>>>,
    rate: u32,
}

/// Nothing about it changes while it plays.
impl Diff for VoiceNode {
    fn diff<E: EventQueue>(&self, _: &Self, _: PathBuilder, _: &mut E) {}
}

impl Patch for VoiceNode {
    type Patch = ();

    fn patch(_: &ParamData, _: &[u32]) -> Result<(), PatchError> {
        Err(PatchError::InvalidPath)
    }

    fn apply(&mut self, (): ()) {}
}

impl AudioNode for VoiceNode {
    type Configuration = EmptyConfig;

    fn info(&self, _: &EmptyConfig) -> Result<AudioNodeInfo, NodeError> {
        let channels = ChannelConfig { num_inputs: ChannelCount::ZERO, num_outputs: ChannelCount::STEREO };
        Ok(AudioNodeInfo::new().debug_name("voice").channel_config(channels))
    }

    fn construct_processor(
        &self,
        _: &EmptyConfig,
        _: ConstructProcessorContext,
    ) -> Result<impl AudioNodeProcessor, NodeError> {
        let samples = self.samples.lock().unwrap_or_else(PoisonError::into_inner).take();
        Ok(Voice { samples, home: self.samples.clone(), sound: Resampled::new(self.rate), piece: vec![0.0; PIECE] })
    }
}

struct Voice {
    samples: Option<HeapCons<f32>>,
    /// Where they go back to when this ends, because it can be made again.
    home: Arc<Mutex<Option<HeapCons<f32>>>>,
    sound: Resampled,
    piece: Vec<f32>,
}

impl Drop for Voice {
    fn drop(&mut self) {
        if let Ok(mut home) = self.home.try_lock() {
            *home = self.samples.take();
        }
    }
}

impl AudioNodeProcessor for Voice {
    fn process(&mut self, info: &ProcInfo, buffers: ProcBuffers, _: &mut ProcExtra) -> ProcessStatus {
        let Some(samples) = &mut self.samples else { return ProcessStatus::ClearAllOutputs };
        loop {
            let came = samples.pop_slice(&mut self.piece);
            if came == 0 {
                break;
            }
            self.sound.buffer.push(&self.piece[..came]);
        }
        let Some((left, others)) = buffers.outputs.split_first_mut() else { return ProcessStatus::ClearAllOutputs };
        let step = self.sound.rate as f32 / info.sample_rate.get() as f32;
        for sample in left[..info.frames].iter_mut() {
            *sample = self.sound.next(step);
        }
        for other in others {
            other[..info.frames].copy_from_slice(&left[..info.frames]);
        }
        ProcessStatus::OutputsModified
    }
}

/// Reads a voice at the rate that the sound card wants.
struct Resampled {
    buffer: Buffer,
    rate: u32,
    /// The samples before and after, and how far it is between them.
    around: [f32; 2],
    between: f32,
}

impl Resampled {
    fn new(rate: u32) -> Self {
        Self { buffer: Buffer::new(rate), rate, around: [0.0; 2], between: 0.0 }
    }

    fn next(&mut self, step: f32) -> f32 {
        self.between += step;
        while self.between >= 1.0 {
            self.between -= 1.0;
            let mut next = [0.0];
            self.buffer.pull(&mut next);
            self.around = [self.around[1], next[0]];
        }
        self.around[0].lerp(self.around[1], self.between)
    }
}

/// What a player's voice goes through, to take away with them.
#[derive(Component)]
struct Chain {
    volume: Entity,
    all: Vec<Entity>,
}

/// Put this on a player's own entity to let their voice come from somewhere:
/// from an entity with an [`Emitter`](crate::audio::Emitter), such as the
/// head of their figure. Without it, or once it is removed, a voice sounds
/// like a radio.
#[cfg(feature = "3d")]
#[derive(Component, Clone, Copy, Debug, PartialEq)]
#[component(immutable)]
pub struct VoiceFrom(pub Entity);

/// How loud loops are while someone talks.
const WHILE_TALKING: f32 = 0.35;

/// Only for a copy that has sound.
pub(crate) fn play_voices(app: &mut App) {
    app.register_node::<VoiceNode>().add_observer(play).add_observer(stop).add_systems(Update, (duck, volumes));
    #[cfg(feature = "3d")]
    app.add_systems(Update, place).add_observer(unplace);
}

fn play(new: On<Insert<Mouth>>, mouths: Query<(&Mouth, Option<&Chain>)>, mut commands: Commands) {
    let Ok((mouth, before)) = mouths.get(new.entity) else { return };
    before.into_iter().flat_map(|chain| &chain.all).for_each(|node| commands.entity(*node).despawn());
    let place = commands.spawn(SpatialBasicNode::default()).id();
    commands.entity(place).connect(MainBus);
    let volume = commands.spawn(VolumeNode::from_linear(0.0)).id();
    commands.entity(volume).connect(place);
    let voice = commands.spawn(VoiceNode { samples: mouth.heard.clone(), rate: mouth.rate }).id();
    commands.entity(voice).connect(volume);
    commands.entity(new.entity).insert(Chain { volume, all: vec![voice, volume, place] });
}

fn stop(gone: On<Remove<Mouth>>, chains: Query<&Chain>, mut commands: Commands) {
    if let Ok(chain) = chains.get(gone.entity) {
        chain.all.iter().for_each(|node| commands.entity(*node).try_despawn());
        commands.entity(gone.entity).try_remove::<Chain>();
    }
}

fn volumes(settings: Res<AudioSettings>, chains: Query<&Chain>, mut nodes: Query<&mut VolumeNode>) {
    let volume = Volume::Linear(settings.gain(Bus::Voice));
    for chain in &chains {
        if let Ok(mut node) = nodes.get_mut(chain.volume)
            && node.volume != volume
        {
            node.volume = volume;
        }
    }
}

/// Lets voices come from where the game says.
#[cfg(feature = "3d")]
fn place(
    mut chains: Query<(&mut Chain, &VoiceFrom), Or<(Changed<VoiceFrom>, Changed<Chain>)>>,
    placed: Query<&crate::audio::Placed>,
    echo: Res<crate::audio::Echo>,
    mut commands: Commands,
) {
    for (mut chain, from) in &mut chains {
        let place = chain.all[2];
        let sends = match placed.get(place) {
            Ok(placed) => placed.echo,
            Err(_) => {
                let sends = commands.spawn(VolumeNode::from_linear(0.0)).id();
                commands.entity(sends).connect(echo.0);
                commands.entity(place).connect(sends);
                chain.bypass_change_detection().all.push(sends);
                sends
            }
        };
        commands.entity(place).insert(crate::audio::Placed { from: from.0, place, echo: sends });
    }
}

/// Someone without a place sounds like a radio again.
#[cfg(feature = "3d")]
fn unplace(gone: On<Remove<VoiceFrom>>, mut commands: Commands) {
    // Afterwards, because whoever leaves loses everything at once.
    let player = gone.entity;
    commands.queue(move |world: &mut World| world.run_system_cached_with(on_the_radio, player));
}

#[cfg(feature = "3d")]
fn on_the_radio(player: In<Entity>, mut chains: Query<&mut Chain, With<Mouth>>, mut commands: Commands) {
    let Ok(mut chain) = chains.get_mut(*player) else { return };
    // Only one that had a place has the last one, for its echo.
    let chain = chain.bypass_change_detection();
    if let Some(sends) = chain.all.get(3).copied() {
        chain.all.truncate(3);
        commands.entity(sends).try_despawn();
        let place = commands.spawn(SpatialBasicNode::default()).id();
        commands.entity(place).connect(MainBus);
        let old = std::mem::replace(&mut chain.all[2], place);
        commands.entity(chain.volume).connect(place);
        commands.entity(old).try_despawn();
    }
}

/// Turn the music down so that others can be understood.
fn duck(
    talking: Query<(), (With<Speaking>, Without<Controlled>)>,
    mut ducking: ResMut<Ducking>,
    time: Res<Time<Real>>,
    mut ours: Local<bool>,
) {
    let target = if talking.is_empty() { 1.0 } else { WHILE_TALKING };
    // Leave it alone while nobody talks, in case the game uses it too.
    *ours |= target < 1.0;
    if *ours {
        let share = 1.0 - (-time.delta_secs() * 8.0).exp();
        ducking.0 += (target - ducking.0) * share;
        if target == 1.0 && ducking.0 > 0.99 {
            ducking.0 = 1.0;
            *ours = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_voice_keeps_its_pitch_at_the_rate_of_the_sound_card() {
        let mut sound = Resampled::new(24_000);
        let wave = |i: usize| (i as f32 * std::f32::consts::TAU * 440.0 / 24_000.0).sin();
        sound.buffer.push(&(0..6000).map(wave).collect::<Vec<_>>());
        let heard: Vec<f32> = (0..9600).map(|_| sound.next(0.5)).collect();
        let ups = heard.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count();
        // 0.2 seconds of 440 hertz.
        assert!((87..=89).contains(&ups), "{ups}");
        assert!(heard.iter().all(|s| s.abs() <= 1.0));
    }

    /// Someone who talks through the whole engine, into memory.
    #[cfg(feature = "3d")]
    #[test]
    fn a_voice_is_heard_from_where_its_figure_is() {
        use super::super::{Codec, Said};
        use crate::audio::Emitter;
        use crate::audio::tests::rendered::{FRAME, Heard, RATE, loudness};

        let mut heard = Heard::new();
        // The engine has some of its own.
        heard.play(1);
        let places = |app: &mut App| app.world_mut().query::<&SpatialBasicNode>().iter(app.world()).count();
        let before = places(&mut heard.app);
        let figure = (Emitter { echo: 0.0, ..default() }, Transform::from_xyz(4.0, 0.0, 0.0));
        let figure = heard.app.world_mut().spawn(figure).id();
        let player = heard.app.world_mut().spawn(Mouth::new(RATE, Codec::Plain)).id();
        let mut number = 0;
        // They talk for some frames, and this is the last half of it.
        let mut talk = |heard: &mut Heard, volume: f32| {
            let mut ears = [Vec::new(), Vec::new()];
            for frame in 0..40 {
                let piece: Vec<f32> =
                    (0..FRAME).map(|i| ((number as usize * FRAME + i) as f32 * 0.06).sin() * volume).collect();
                let said = Said { number, codec: Codec::Plain, data: Vec::new() };
                number += 1;
                assert!(heard.app.world_mut().get_mut::<Mouth>(player).unwrap().say(&said, &piece));
                let now = heard.play(1);
                if frame >= 20 {
                    ears.iter_mut().zip(now).for_each(|(all, now)| all.extend(now));
                }
            }
            ears.map(|ear| loudness(&ear))
        };
        let [left, right] = talk(&mut heard, 0.3);
        assert!(left > 0.1 && (left - right).abs() < 0.001, "like a radio: {left} {right}");

        heard.app.world_mut().entity_mut(player).insert(VoiceFrom(figure));
        let [far_left, far_right] = talk(&mut heard, 0.3);
        assert!(far_right > far_left * 1.2 && far_right < right * 0.7, "{far_left} {far_right}");

        heard.app.world_mut().entity_mut(figure).get_mut::<Emitter>().unwrap().muffled = 1.0;
        let [_, dull] = talk(&mut heard, 0.3);
        assert!(dull < far_right * 0.7, "{dull} {far_right}");

        heard.app.world_mut().entity_mut(player).remove::<VoiceFrom>();
        let [again_left, again_right] = talk(&mut heard, 0.3);
        let same = (again_left - left).abs() < 0.01 && (again_right - right).abs() < 0.01;
        assert!(same, "like a radio again: {again_left} {again_right}");

        // Whoever leaves takes everything along, also from a place.
        heard.app.world_mut().entity_mut(player).insert(VoiceFrom(figure));
        heard.play(1);
        heard.app.world_mut().despawn(player);
        heard.play(5);
        assert!(loudness(&heard.play(5)[0]) < 0.001);
        let world = heard.app.world_mut();
        assert_eq!(world.query::<&VoiceNode>().iter(world).count(), 0);
        assert_eq!(places(&mut heard.app), before, "nothing of it is left");
    }
}
