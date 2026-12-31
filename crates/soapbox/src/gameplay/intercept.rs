use super::Targetable;
use bevy::math::NormedVectorSpace;

/// A target moving at a known velocity in world coordinates.
pub trait MovingTarget: Targetable {
    /// Displacement per second.
    fn velocity(&self) -> Self::Position;
}

/// Extrapolate constant velocity for a finite, nonnegative time in seconds.
/// Invalid inputs and nonfinite predictions give no position.
pub fn predicted_position<T: MovingTarget>(target: &T, seconds: f32) -> Option<T::Position> {
    if !seconds.is_finite() || seconds < 0. {
        return None;
    }
    let at = target.target_position() + target.velocity() * seconds;
    at.norm().is_finite().then_some(at)
}

/// Earliest nonnegative intercept time in seconds for a straight projectile
/// with constant world speed. Returns zero at the origin, or none for an
/// unreachable target, invalid coordinates or a nonpositive or invalid speed.
/// Works with `Vec2`, `Vec3` and other vectors exposing their coordinates.
pub fn intercept_time<T: MovingTarget, const N: usize>(origin: T::Position, speed: f32, target: &T) -> Option<f32>
where
    T::Position: AsRef<[f32; N]>,
{
    if !speed.is_finite() || speed <= 0. {
        return None;
    }
    let offset = target.target_position() - origin;
    let velocity = target.velocity();
    // Solve |offset + velocity*t|^2 = speed^2*t^2. Accumulate in double
    // precision so a small closing speed survives the subtraction.
    let (mut a, mut b, mut c) = (0_f64, 0_f64, 0_f64);
    for (&x, &v) in offset.as_ref().iter().zip(velocity.as_ref()) {
        let (x, v) = (f64::from(x), f64::from(v));
        a += v * v;
        b += x * v;
        c += x * x;
    }
    a -= f64::from(speed).powi(2);
    if !a.is_finite() || !b.is_finite() || !c.is_finite() {
        return None;
    }
    if c == 0. {
        return Some(0.);
    }
    let discriminant = b * b - a * c;
    if discriminant < 0. || (a >= 0. && b >= 0.) {
        return None;
    }
    // Rationalize the smaller root for approaching targets. This also
    // covers the linear case where both speeds are equal.
    let time = if b < 0. { c / (discriminant.sqrt() - b) } else { (-b - discriminant.sqrt()) / a } as f32;
    time.is_finite().then_some(time)
}

/// Unit direction for the earliest intercept. Coincident positions have
/// no unique direction. Like [`intercept_time`], this ignores obstacles.
pub fn intercept_direction<T: MovingTarget, const N: usize>(
    origin: T::Position,
    speed: f32,
    target: &T,
) -> Option<T::Position>
where
    T::Position: AsRef<[f32; N]>,
{
    let time = intercept_time(origin, speed, target)?;
    let offset = predicted_position(target, time)? - origin;
    let length = offset.norm();
    (length.is_finite() && length > 0.).then(|| offset / length)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::math::{Vec2, Vec3};

    struct Motion<V>(V, V);
    impl<V: NormedVectorSpace<Scalar = f32>> Targetable for Motion<V> {
        type Position = V;
        type Key = ();
        fn target_key(&self) {}
        fn target_position(&self) -> V {
            self.0
        }
    }

    impl<V: NormedVectorSpace<Scalar = f32>> MovingTarget for Motion<V> {
        fn velocity(&self) -> V {
            self.1
        }
    }

    #[test]
    fn the_first_intercept_solves_crossing_approaching_and_receding_motion() {
        let target = Motion(Vec3::X * 8., Vec3::Z * 3.);
        let time = intercept_time(Vec3::ZERO, 5., &target).unwrap();
        assert_eq!(time, 2.);
        let direction = intercept_direction(Vec3::ZERO, 5., &target).unwrap();
        assert_eq!(direction, Vec3::new(0.8, 0., 0.6));
        assert_eq!(direction * 5. * time, predicted_position(&target, time).unwrap());
        let time = |velocity| intercept_time(Vec2::X, 5., &Motion(Vec2::X * 21., velocity));
        assert_eq!(time(Vec2::ZERO), Some(4.));
        assert_eq!(time(Vec2::X * 3.), Some(10.));
        assert_eq!(time(Vec2::X * (-5.)), Some(2.));
        assert_eq!(time(Vec2::X * (-15.)), Some(1.));
        assert_eq!(time(Vec2::new(-4., 5.)), Some(5.));
        assert_eq!(time(Vec2::X * 5.), None);
        assert_eq!(time(Vec2::X * 6.), None);
        assert_eq!(time(Vec2::Y * 6.), None);
    }

    #[test]
    fn invalid_inputs_and_coincident_positions_have_no_aim_direction() {
        let target = Motion(Vec2::ONE, Vec2::X);
        assert_eq!(predicted_position(&target, 0.), Some(Vec2::ONE));
        assert_eq!(intercept_time(Vec2::ONE, 1., &target), Some(0.));
        assert_eq!(intercept_direction(Vec2::ONE, 1., &target), None);
        assert_eq!(intercept_time(Vec2::NAN, 1., &target), None);
        assert_eq!(intercept_time(Vec2::ZERO, 0., &target), None);
        for bad in [-1., f32::NAN, f32::INFINITY] {
            assert_eq!(intercept_time(Vec2::ZERO, bad, &target), None);
            assert_eq!(predicted_position(&target, bad), None);
        }
    }
}
