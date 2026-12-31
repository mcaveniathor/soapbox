//! Voice between arriving, in uneven pieces, and being played.

use std::collections::VecDeque;

/// Holds a little sound back, so that a late piece doesn't leave a gap.
#[derive(Debug)]
pub(super) struct Buffer {
    rate: u32,
    samples: VecDeque<f32>,
    /// Waiting until there is enough to start.
    filling: bool,
}

/// How much to have before playing, in seconds.
const START: f32 = 0.08;
/// The most to have. With more, the player would hear everything late.
const MOST: f32 = 0.4;
/// The most samples to push at once.
pub(super) const PIECE: usize = 256;

impl Buffer {
    pub fn new(rate: u32) -> Self {
        // Never grows after this: the sound thread mustn't ask for memory.
        let most = (rate as f32 * MOST) as usize + PIECE;
        Self { rate, samples: VecDeque::with_capacity(most), filling: true }
    }

    fn seconds(&self, seconds: f32) -> usize {
        (self.rate as f32 * seconds) as usize
    }

    pub fn push(&mut self, samples: &[f32]) {
        self.samples.extend(samples);
        if self.samples.len() > self.seconds(MOST) {
            let skip = self.samples.len() - self.seconds(START);
            self.samples.drain(..skip);
        }
    }

    /// The next sound to play, and silence when there is none.
    pub fn pull(&mut self, out: &mut [f32]) {
        if self.samples.len() >= self.seconds(START) {
            self.filling = false;
        }
        for sample in out.iter_mut() {
            *sample = if self.filling { 0.0 } else { self.samples.pop_front().unwrap_or(0.0) };
        }
        if self.samples.is_empty() {
            self.filling = true;
        }
    }
}

/// Lets through what is newer than the last, because the network can deliver
/// things late or twice.
#[derive(Default, Debug)]
pub(super) struct Newer(Option<u16>);

impl Newer {
    pub fn accept(&mut self, number: u16) -> bool {
        // The numbers start over after 65535.
        let newer = self.0.is_none_or(|last| (number.wrapping_sub(last) as i16) > 0);
        if newer {
            self.0 = Some(number);
        }
        newer
    }
}

pub(super) fn to_bytes(samples: impl Iterator<Item = f32>) -> Vec<u8> {
    samples.flat_map(|s| ((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes()).collect()
}

pub(super) fn from_bytes(bytes: &[u8]) -> Vec<f32> {
    bytes.as_chunks().0.iter().map(|&pair| i16::from_le_bytes(pair) as f32 / 32768.0).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_late_then_plays_without_gaps() {
        let mut buffer = Buffer::new(1000);
        let mut out = [1.0; 10];
        buffer.push(&[0.5; 50]);
        buffer.pull(&mut out);
        assert_eq!(out, [0.0; 10], "80 needed");
        buffer.push(&[0.5; 40]);
        buffer.pull(&mut out);
        assert_eq!(out, [0.5; 10]);
        let mut rest = [1.0; 100];
        buffer.pull(&mut rest);
        assert!(rest[..80].iter().all(|s| *s == 0.5) && rest[80..].iter().all(|s| *s == 0.0));
        buffer.push(&[0.5; 10]);
        buffer.pull(&mut out);
        assert_eq!(out, [0.0; 10], "waits again");
    }

    #[test]
    fn never_asks_for_memory_while_it_plays() {
        let mut buffer = Buffer::new(48_000);
        let before = buffer.samples.capacity();
        for _ in 0..1000 {
            buffer.push(&[0.1; PIECE]);
        }
        assert_eq!(buffer.samples.capacity(), before);
    }

    #[test]
    fn does_not_fall_behind() {
        let mut buffer = Buffer::new(1000);
        buffer.push(&[0.1; 1000]);
        assert_eq!(buffer.samples.len(), 80);
    }

    #[test]
    fn late_and_double_pieces_are_dropped() {
        let mut newer = Newer::default();
        let accepted = [10, 11, 11, 9, 14, 65535, 13].map(|n| newer.accept(n));
        assert_eq!(accepted, [true, true, false, false, true, false, false]);
        let mut around = Newer(Some(65534));
        assert!(around.accept(65535) && around.accept(0) && !around.accept(65535));
    }

    #[test]
    fn bytes_and_back() {
        let samples = [0.0, 0.5, -0.5, 0.999, -1.0];
        let back = from_bytes(&to_bytes(samples.into_iter()));
        assert!(back.len() == 5 && samples.iter().zip(&back).all(|(a, b)| (a - b).abs() < 1e-4), "{back:?}");
    }
}
