//! Sight, hearing and detection for game rules. No renderer, audio or physics
//! is needed. Supply the world's obstructions and sound paths as functions.
//!
//! ```
//! use soapbox::prelude::*;
//!
//! let eye = VisionCone { range: 10., half_angle: 0.6 };
//! let mut suspicion = Awareness::new(2);
//! let seen = eye.sees(Vec3::ZERO, Vec3::X, Vec3::X * 4., |_, _| true);
//! assert!(!suspicion.tick(seen));
//! assert!(suspicion.tick(seen));
//! ```

mod sight;
pub use sight::LineOfSight;

use bevy::math::NormedVectorSpace;

/// A view centered on a direction, in two or three dimensions.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VisionCone {
    /// Maximum distance, inclusive. Must be finite and positive.
    pub range: f32,
    /// Radians from the center to either edge, from zero to pi.
    pub half_angle: f32,
}

impl VisionCone {
    /// Check range and angle before asking whether the segment from eye to
    /// target is clear. The facing vector need not be normalized. Invalid
    /// cones, zero facing and nonfinite vectors see nothing. A point at the
    /// eye is inside every valid cone.
    pub fn sees<V: NormedVectorSpace<Scalar = f32> + AsRef<[f32; N]>, const N: usize>(
        &self,
        eye: V,
        facing: V,
        target: V,
        clear: impl FnOnce(V, V) -> bool,
    ) -> bool {
        let offset = target - eye;
        let distance = offset.norm();
        let length = facing.norm();
        if !self.range.is_finite()
            || self.range <= 0.
            || !distance.is_finite()
            || distance > self.range
            || !(0. ..=std::f32::consts::PI).contains(&self.half_angle)
            || !length.is_finite()
            || length == 0.
        {
            return false;
        }
        if distance == 0. {
            return clear(eye, target);
        }
        let forward = facing / length;
        let toward = offset / distance;
        let dot: f32 = forward.as_ref().iter().zip(toward.as_ref()).map(|(a, b)| a * b).sum();
        // Normalizing both vectors can round a point on the edge just outside.
        dot + f32::EPSILON >= self.half_angle.cos() && clear(eye, target)
    }
}

/// A sound for gameplay. Hearing it does not depend on the player's volume.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Noise<P> {
    /// Where to investigate.
    pub origin: P,
    /// Distance at which the noise fades to silence.
    pub range: f32,
}

/// Pick the strongest audible noise by the fraction of its range left.
/// Supply travel distance from the listener, including any muffling as
/// extra distance. Return `None` for blocked paths. Invalid distances or
/// ranges are ignored. Earlier noises win ties, so use a stable order.
pub fn loudest_noise<P: Copy>(
    noises: impl IntoIterator<Item = Noise<P>>,
    mut distance: impl FnMut(P) -> Option<f32>,
) -> Option<Noise<P>> {
    let mut nearest = 1.;
    let mut heard = None;
    for noise in noises {
        if noise.range.is_finite()
            && noise.range > 0.
            && let Some(d) = distance(noise.origin)
            && d >= 0.
            && d / noise.range < nearest
        {
            nearest = d / noise.range;
            heard = Some(noise);
        }
    }
    heard
}

/// Evidence accumulated by one observer. Use one per target for independent
/// detection, or one per observer when any sighting raises the same alarm.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Awareness {
    ticks: u32,
    threshold: u32,
}

impl Awareness {
    /// Set the evidence needed for detection, at least one tick. Each
    /// visible tick adds one and each hidden tick removes one, down to zero.
    pub fn new(threshold: u32) -> Self {
        Self { ticks: 0, threshold: threshold.max(1) }
    }

    /// Gain one tick of evidence while visible or lose one while hidden.
    /// Returns true only on crossing the threshold from below.
    pub fn tick(&mut self, visible: bool) -> bool {
        if visible && self.ticks < self.threshold {
            self.ticks += 1;
            return self.ticks == self.threshold;
        }
        if !visible {
            self.ticks = self.ticks.saturating_sub(1);
        }
        false
    }

    /// How close the observer is to detection, from zero to one.
    pub fn fraction(&self) -> f32 {
        crate::gameplay::count_fraction(self.ticks, self.threshold)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::math::{Vec2, Vec3};

    #[test]
    fn sight_includes_both_edges_and_checks_cover_only_inside_the_cone() {
        let cone = VisionCone { range: 5., half_angle: std::f32::consts::FRAC_PI_4 };
        for at in [Vec2::ZERO, Vec2::X * 5., Vec2::ONE, Vec2::new(1., -1.)] {
            assert!(cone.sees(Vec2::ZERO, Vec2::X * 2., at, |a, b| a == Vec2::ZERO && b == at));
        }
        for at in [Vec2::NEG_X, Vec2::new(1., 1.01), Vec2::X * 5.01, Vec2::NAN] {
            assert!(!cone.sees(Vec2::ZERO, Vec2::X, at, |_, _| panic!("unneeded cast")));
        }
        assert!(!cone.sees(Vec3::Y, Vec3::Z, Vec3::Y + Vec3::Z, |_, _| false));
        assert!(cone.sees(Vec3::Y, Vec3::Z, Vec3::Y + Vec3::Z, |_, _| true));
        assert!(!cone.sees(Vec3::Y, Vec3::ZERO, Vec3::Y, |_, _| true));
        let ray = VisionCone { half_angle: 0., ..cone };
        assert!(ray.sees(Vec2::ZERO, Vec2::ONE, Vec2::ONE, |_, _| true));
    }

    #[test]
    fn sight_handles_elevation_and_rejects_invalid_observers_before_casting() {
        let eye = Vec3::new(2., 0., -4.);
        let cone = VisionCone { range: 12., half_angle: 0.3 };
        let facing = Vec3::new(1., 2., -1.);
        let target = eye + facing * 4.;
        assert!(cone.sees(eye, facing, target, |_, _| true));
        assert!(!cone.sees(eye, facing, target.with_y(0.), |_, _| true));
        let never = |_: Vec3, _: Vec3| panic!("invalid observer");
        for range in [0., -1., f32::NAN, f32::INFINITY] {
            assert!(!VisionCone { range, ..cone }.sees(eye, facing, eye, never));
        }
        for half_angle in [-0.1, 3.2, f32::NAN] {
            assert!(!VisionCone { half_angle, ..cone }.sees(eye, facing, target, never));
        }
        for bad in [Vec3::NAN, Vec3::INFINITY] {
            assert!(!cone.sees(bad, facing, target, never));
            assert!(!cone.sees(eye, bad, target, never));
        }
    }

    #[test]
    fn hearing_respects_blocked_paths_falloff_and_tie_order() {
        let sound = |origin, range| Noise { origin, range };
        let sounds = [sound(0, 1.), sound(1, 2.), sound(2, 10.), sound(3, 15.)];
        assert_eq!(loudest_noise(sounds, |p| (p > 0).then_some(p as f32)), Some(sounds[2]));
        assert_eq!(loudest_noise(sounds, |_| Some(0.)), Some(sounds[0]));
        for d in [2., 3., -1., f32::NAN, f32::INFINITY] {
            assert_eq!(loudest_noise([sounds[1]], |_| Some(d)), None);
        }
        for r in [0., -1., f32::INFINITY, f32::NAN] {
            assert_eq!(loudest_noise([sound(0, r)], |_| panic!("invalid sound")), None);
        }
    }

    #[test]
    fn the_meter_fills_only_on_detection_even_for_a_long_watch() {
        let mut meter = Awareness { ticks: u32::MAX - 1, threshold: u32::MAX };
        assert!(meter.fraction() < 1.);
        assert!(meter.tick(true));
        assert_eq!(meter.fraction(), 1.);
    }

    #[test]
    fn brief_cover_removes_only_the_time_spent_hidden() {
        let mut meter = Awareness::new(3);
        let alerts = [true, true, false, true, true].map(|seen| meter.tick(seen));
        assert_eq!(alerts, [false, false, false, false, true]);
    }

    #[test]
    fn suspicion_fades_and_only_crossing_the_limit_triggers_detection() {
        let mut meter = Awareness::new(2);
        assert!(!meter.tick(false));
        assert!(!meter.tick(true));
        assert_eq!(meter.fraction(), 0.5);
        assert!(!meter.tick(false));
        assert_eq!(meter.fraction(), 0.);
        assert!(!meter.tick(true));
        assert!(meter.tick(true));
        assert!(!meter.tick(true));
        assert_eq!(meter.fraction(), 1.);
        assert!(!meter.tick(false));
        assert!(meter.tick(true));
        assert!(Awareness::new(0).tick(true));
    }
}
