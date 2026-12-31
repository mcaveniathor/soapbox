use bevy::math::{NormedVectorSpace, Vec2, VectorSpace};

use super::{MovingTarget, predicted_position};

/// An actor that steers toward a desired velocity. Helpers return the next
/// velocity, leaving movement and collision handling to the game.
pub trait SteeringAgent {
    /// A vector such as `Vec2` or `Vec3`.
    type Position: NormedVectorSpace<Scalar = f32>;
    /// Current position in world units.
    fn position(&self) -> Self::Position;
    /// Current velocity in world units per second.
    fn velocity(&self) -> Self::Position;
    /// Maximum speed in world units per second.
    fn max_speed(&self) -> f32;
    /// Maximum change in velocity per second.
    fn max_acceleration(&self) -> f32;
}

fn limit<V: NormedVectorSpace<Scalar = f32>>(v: V, max: f32) -> V {
    let length = v.norm();
    if !length.is_finite() || max <= 0. {
        V::ZERO
    } else if length > max {
        v * (max / length)
    } else {
        v
    }
}

/// Approach a desired velocity over `seconds`, respecting acceleration and
/// speed limits. An initially excessive speed is capped immediately.
/// Nonfinite inputs or negative limits return zero. A nonpositive time
/// step leaves the capped velocity unchanged.
pub fn steer_towards<A: SteeringAgent>(agent: &A, desired: A::Position, seconds: f32) -> A::Position {
    let speed = agent.max_speed();
    let accel = agent.max_acceleration();
    if !speed.is_finite()
        || speed <= 0.
        || !accel.is_finite()
        || accel < 0.
        || !seconds.is_finite()
        || !desired.norm().is_finite()
        || !agent.velocity().norm().is_finite()
    {
        return A::Position::ZERO;
    }
    let current = limit(agent.velocity(), speed);
    let change = limit(desired, speed) - current;
    limit(current + limit(change, accel * seconds.max(0.)), speed)
}

fn head<A: SteeringAgent>(agent: &A, delta: A::Position, slow_radius: f32, seconds: f32) -> A::Position {
    let distance = delta.norm();
    if !distance.is_finite() {
        return A::Position::ZERO;
    }
    let desired =
        if distance == 0. { A::Position::ZERO } else { delta / distance.max(slow_radius) * agent.max_speed() };
    steer_towards(agent, desired, seconds)
}

/// Accelerate toward a point at full speed, braking at exact coincidence.
pub fn seek<A: SteeringAgent>(agent: &A, target: A::Position, seconds: f32) -> A::Position {
    head(agent, target - agent.position(), 0., seconds)
}

/// Accelerate away from a point. Brake if there is no direction away.
pub fn flee<A: SteeringAgent>(agent: &A, threat: A::Position, seconds: f32) -> A::Position {
    head(agent, agent.position() - threat, 0., seconds)
}

/// Approach a destination, reducing desired speed linearly inside the
/// slowing radius. A zero radius behaves like [`seek`].
pub fn arrive<A: SteeringAgent>(agent: &A, target: A::Position, slow_radius: f32, seconds: f32) -> A::Position {
    if !slow_radius.is_finite() || slow_radius < 0. {
        return A::Position::ZERO;
    }
    head(agent, target - agent.position(), slow_radius, seconds)
}

/// Seek a moving target's predicted position after `lookahead` seconds.
/// Invalid predictions produce zero velocity.
pub fn pursue<A: SteeringAgent, T: MovingTarget<Position = A::Position>>(
    agent: &A,
    target: &T,
    lookahead: f32,
    seconds: f32,
) -> A::Position {
    predicted_position(target, lookahead).map_or(A::Position::ZERO, |at| seek(agent, at, seconds))
}

/// Flee the predicted position of a moving threat.
pub fn evade<A: SteeringAgent, T: MovingTarget<Position = A::Position>>(
    agent: &A,
    threat: &T,
    lookahead: f32,
    seconds: f32,
) -> A::Position {
    predicted_position(threat, lookahead).map_or(A::Position::ZERO, |at| flee(agent, at, seconds))
}

/// Circle a point in 2D. Blend tangential motion with a radial correction
/// toward the desired radius. Start east if exactly at the center.
pub fn orbit<A: SteeringAgent<Position = Vec2>>(
    agent: &A,
    center: Vec2,
    radius: f32,
    clockwise: bool,
    seconds: f32,
) -> Vec2 {
    let delta = agent.position() - center;
    let distance = delta.length();
    if !distance.is_finite() || !radius.is_finite() || radius <= 0. {
        return Vec2::ZERO;
    }
    if distance == 0. {
        return steer_towards(agent, Vec2::X * agent.max_speed(), seconds);
    }
    let out = delta / distance;
    let tangent = if clockwise { -out.perp() } else { out.perp() };
    let correction = ((radius - distance) / radius).clamp(-1., 1.);
    steer_towards(agent, (tangent + out * correction) * agent.max_speed(), seconds)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::Targetable;
    use bevy::math::Vec3;

    struct Agent<V>(V);
    impl<V: NormedVectorSpace<Scalar = f32>> SteeringAgent for Agent<V> {
        type Position = V;
        fn position(&self) -> V {
            V::ZERO
        }
        fn velocity(&self) -> V {
            self.0
        }
        fn max_speed(&self) -> f32 {
            8.
        }
        fn max_acceleration(&self) -> f32 {
            4.
        }
    }

    struct Crossing;
    impl Targetable for Crossing {
        type Position = Vec3;
        type Key = u8;
        fn target_position(&self) -> Vec3 {
            -Vec3::X
        }
        fn target_key(&self) -> u8 {
            0
        }
    }
    impl MovingTarget for Crossing {
        fn velocity(&self) -> Vec3 {
            Vec3::X * 2.
        }
    }

    #[test]
    fn acceleration_and_speed_are_bounded_even_when_braking() {
        let a = Agent(Vec3::Z * 10.);
        assert_eq!(seek(&a, Vec3::X, 0.), Vec3::Z * 8.);
        assert_eq!(seek(&a, Vec3::ZERO, 0.25), Vec3::Z * 7.);
        assert_eq!(steer_towards(&a, -Vec3::Z * 20., 6.), -Vec3::Z * 8.);
        assert_eq!(steer_towards(&a, Vec3::NAN, 1.), Vec3::ZERO);
        assert_eq!(seek(&a, Vec3::X, f32::INFINITY), Vec3::ZERO);
    }

    #[test]
    fn arrival_slows_and_prediction_can_reverse_a_chase() {
        let a = Agent(Vec3::ZERO);
        assert_eq!(seek(&a, Vec3::Z, 0.25), Vec3::Z);
        assert_eq!(arrive(&a, Vec3::Z, 4., 2.), Vec3::Z * 2.);
        assert_eq!(arrive(&a, Vec3::Z, 0., 2.), Vec3::Z * 8.);
        assert_eq!(arrive(&a, Vec3::Z, -1., 2.), Vec3::ZERO);
        assert_eq!(pursue(&a, &Crossing, 0., 1.), -Vec3::X * 4.);
        assert_eq!(pursue(&a, &Crossing, 1., 1.), Vec3::X * 4.);
        assert_eq!(evade(&a, &Crossing, 1., 1.), -Vec3::X * 4.);
        assert_eq!(evade(&a, &Crossing, -1., 1.), Vec3::ZERO);
    }

    #[test]
    fn orbits_turn_both_ways_and_correct_the_radius() {
        let a = Agent(Vec2::ZERO);
        assert_eq!(orbit(&a, Vec2::ZERO, 1., true, 2.), Vec2::X * 8.);
        assert_eq!(orbit(&a, -Vec2::X, 1., true, 2.), -Vec2::Y * 8.);
        assert_eq!(orbit(&a, -Vec2::X, 1., false, 2.), Vec2::Y * 8.);
        assert!(orbit(&a, -Vec2::X, 0.5, false, 2.).x < 0.);
        assert!(orbit(&a, -Vec2::X, 2., true, 2.).x > 0.);
        assert_eq!(orbit(&a, -Vec2::X, 0., false, 2.), Vec2::ZERO);
    }
}
