//! Sounds made from numbers, until there are recordings, or for good.
//!
//! ```no_run
//! use soapbox::prelude::*;
//! use soapbox::synth;
//!
//! fn clank(mut sounds: ResMut<Assets<AudioSample>>, mut commands: Commands) {
//!     // Two tones like those of a pipe, and the knock that starts them.
//!     let mut clank = synth::ring(&[(310.0, 0.25, 1.0), (847.0, 0.13, 0.5)], 0.9);
//!     synth::add(&mut clank, &synth::fading(synth::hiss(0.05, 1), 0.01), 0.0, 0.5);
//!     commands.spawn(sound(sounds.add(synth::finish(clank, 0.8)), Bus::Effects, 1.0));
//! }
//! ```
//!
//! Everything has one channel and [`RATE`] samples a second.

use std::f32::consts::TAU;

use crate::audio::{AudioSample, samples};
use crate::rng::Rng;

/// Samples in a second.
pub const RATE: u32 = 44_100;

fn count(seconds: f32) -> usize {
    (seconds.max(0.0) * RATE as f32) as usize
}

/// Something that was struck. Each of its tones has a pitch in hertz, how long
/// it takes to fade to a third, in seconds, and how loud it is.
pub fn ring(tones: &[(f32, f32, f32)], seconds: f32) -> Vec<f32> {
    from(seconds, |t| {
        tones.iter().map(|(hertz, fades, loud)| (t * hertz * TAU).sin() * (-t / fades).exp() * loud).sum()
    })
}

/// Made from what it is at each time, in seconds.
pub fn from(seconds: f32, at: impl Fn(f32) -> f32) -> Vec<f32> {
    (0..count(seconds)).map(|i| at(i as f32 / RATE as f32)).collect()
}

/// White noise, the same each time for the same seed. Filter it to get water,
/// air, or the knock at the start of a sound.
pub fn hiss(seconds: f32, seed: u64) -> Vec<f32> {
    let mut rng = Rng::new(seed);
    (0..count(seconds)).map(|_| rng.range_f32(-1.0, 1.0)).collect()
}

/// Take away what is higher than so many hertz.
pub fn below(mut sound: Vec<f32>, hertz: f32) -> Vec<f32> {
    let share = 1.0 - (-TAU * hertz / RATE as f32).exp();
    // Twice, because once hardly does anything.
    for _ in 0..2 {
        let mut at = 0.0;
        for sample in &mut sound {
            at += (*sample - at) * share;
            *sample = at;
        }
    }
    sound
}

/// Take away what is lower than so many hertz.
pub fn above(sound: Vec<f32>, hertz: f32) -> Vec<f32> {
    let low = below(sound.clone(), hertz);
    sound.iter().zip(low).map(|(all, low)| all - low).collect()
}

/// Let it fade, to a third every so many seconds.
pub fn fading(mut sound: Vec<f32>, seconds: f32) -> Vec<f32> {
    for (i, sample) in sound.iter_mut().enumerate() {
        *sample *= (-(i as f32) / RATE as f32 / seconds).exp();
    }
    sound
}

/// Add one sound to another, from so many seconds into it.
pub fn add(to: &mut Vec<f32>, sound: &[f32], from: f32, loud: f32) {
    let from = count(from);
    if to.len() < from + sound.len() {
        to.resize(from + sound.len(), 0.0);
    }
    for (all, sample) in to[from..].iter_mut().zip(sound) {
        *all += sample * loud;
    }
}

/// Blend the end into the start, so that it can repeat without a click. It
/// gets shorter by that many seconds.
pub fn endless(mut sound: Vec<f32>, blend: f32) -> Vec<f32> {
    let blend = count(blend).min(sound.len() / 2);
    let end = sound.split_off(sound.len() - blend);
    for (i, (start, end)) in sound.iter_mut().zip(end).enumerate() {
        // Noise keeps its loudness with this, unlike with a straight line.
        let part = i as f32 / blend as f32;
        *start = *start * part.sqrt() + end * (1.0 - part).sqrt();
    }
    sound
}

/// Something to play once, with its loudest moment at `peak`.
pub fn finish(mut sound: Vec<f32>, peak: f32) -> AudioSample {
    ends(&mut sound);
    samples(as_loud(sound, peak), RATE)
}

/// Something to repeat, with its loudest moment at `peak`.
pub fn finish_loop(sound: Vec<f32>, peak: f32) -> AudioSample {
    samples(as_loud(sound, peak), RATE)
}

/// Quick fades at both ends, because it clicks otherwise.
fn ends(sound: &mut [f32]) {
    let (start, end) = (count(0.001), count(0.005));
    let len = sound.len();
    for (i, sample) in sound.iter_mut().enumerate() {
        *sample *= (i as f32 / start as f32).min((len - 1 - i) as f32 / end as f32).min(1.0);
    }
}

fn as_loud(sound: Vec<f32>, peak: f32) -> Vec<f32> {
    let loudest = sound.iter().fold(0.0_f32, |max, s| max.max(s.abs())).max(1e-6);
    sound.into_iter().map(|s| s * peak / loudest).collect()
}

/// A short tick.
pub(crate) fn tick() -> AudioSample {
    let mut tick = ring(&[(1800.0, 0.008, 0.6)], 0.045);
    add(&mut tick, &fading(hiss(0.045, 5), 0.008), 0.0, 0.25);
    finish(tick, 0.35)
}

/// Two quick notes: up for yes, down for no.
pub(crate) fn two_notes(first: f32, second: f32) -> AudioSample {
    let note = |hertz: f32| from(0.07, |t| (1.0 - 4.0 * ((t * hertz).fract() - 0.5).abs()) * (-t / 0.03).exp());
    let mut both = note(first);
    add(&mut both, &note(second), 0.07, 1.0);
    finish(both, 0.5)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn loudness(sound: &[f32]) -> f32 {
        (sound.iter().map(|s| s * s).sum::<f32>() / sound.len() as f32).sqrt()
    }

    #[test]
    fn filters_take_their_side() {
        let (deep, high) = (ring(&[(100.0, 99.0, 1.0)], 0.5), ring(&[(6000.0, 99.0, 1.0)], 0.5));
        let left =
            |filter: fn(Vec<f32>, f32) -> Vec<f32>, of: &[f32]| loudness(&filter(of.to_vec(), 800.0)) / loudness(of);
        assert!(left(below, &deep) > 0.9 && left(below, &high) < 0.1);
        assert!(left(above, &deep) < 0.35 && left(above, &high) > 0.9);
    }

    #[test]
    fn made_sounds_start_silent_and_do_not_clip() {
        let mut made = ring(&[(440.0, 0.1, 7.0)], 0.3);
        ends(&mut made);
        let made = as_loud(made, 0.5);
        assert_eq!((made[0], made[made.len() - 1]), (0.0, 0.0));
        assert!(made.iter().all(|s| s.abs() <= 0.5) && made.iter().any(|s| s.abs() > 0.49));
        for sound in [tick(), two_notes(660.0, 990.0)] {
            let seconds = sound.get().len_frames() as f32 / RATE as f32;
            assert!((0.01..0.2).contains(&seconds), "{seconds}");
        }
    }

    #[test]
    fn an_endless_sound_has_no_step_where_it_starts_again() {
        let slow = |t: f32| (t * 7.3 * TAU).sin();
        let once = from(1.0, slow);
        let step = |sound: &[f32]| (sound[0] - sound[sound.len() - 1]).abs();
        assert!(step(&once) > 0.5);
        let again = endless(once, 0.2);
        assert!(step(&again) < 0.01, "{}", step(&again));
        assert_eq!(again.len(), count(1.0) - count(0.2));
    }
}
