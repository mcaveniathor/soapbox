//! Playing the others' voices.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use bevy::audio::{AddAudioSource, AudioPlugin, ChannelCount, Decodable, SampleRate, Source};
use bevy::prelude::*;
use lightyear::prelude::Controlled;

use super::buffer::Buffer;
use super::{Mouth, Speaking};
use crate::audio::{Bus, Ducking, Mix};

/// Someone's voice. It never ends, and is silent while they are.
#[derive(Asset, TypePath, Clone)]
pub(super) struct Stream(Arc<Mutex<Buffer>>);

/// Reads a [`Stream`] a few milliseconds at a time.
pub(super) struct Reader {
    buffer: Arc<Mutex<Buffer>>,
    rate: SampleRate,
    piece: Vec<f32>,
    at: usize,
}

/// How loud loops are while someone talks.
const WHILE_TALKING: f32 = 0.35;

pub(super) fn plugin(app: &mut App) {
    // A copy without a window has no sound.
    if !app.is_plugin_added::<AudioPlugin>() {
        return;
    }
    app.add_audio_source::<Stream>().add_observer(play).add_systems(Update, duck);
}

fn play(new: On<Insert<Mouth>>, mouths: Query<&Mouth>, mut streams: ResMut<Assets<Stream>>, mut commands: Commands) {
    let Ok(mouth) = mouths.get(new.entity) else { return };
    // On the player's own entity, so it stops when they leave.
    commands
        .entity(new.entity)
        .remove::<AudioSink>()
        .insert((AudioPlayer(streams.add(Stream(mouth.buffer.clone()))), Mix::new(Bus::Voice, 1.0)));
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

impl Iterator for Reader {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if self.at >= self.piece.len() {
            self.piece.resize(256, 0.0);
            self.buffer.lock().unwrap_or_else(|e| e.into_inner()).pull(&mut self.piece);
            self.at = 0;
        }
        self.at += 1;
        Some(self.piece[self.at - 1])
    }
}

impl Source for Reader {
    fn current_span_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> ChannelCount {
        ChannelCount::MIN
    }
    fn sample_rate(&self) -> SampleRate {
        self.rate
    }
    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

impl Decodable for Stream {
    type Decoder = Reader;

    fn decoder(&self) -> Reader {
        let rate = self.0.lock().unwrap_or_else(|e| e.into_inner()).rate();
        let rate = SampleRate::new(rate).unwrap_or(SampleRate::MIN);
        Reader { buffer: self.0.clone(), rate, piece: Vec::new(), at: 0 }
    }
}
