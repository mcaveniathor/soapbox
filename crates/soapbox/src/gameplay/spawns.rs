use bevy::math::NormedVectorSpace;

use super::TeamMember;
use crate::rng::Rng;

/// A place where an actor can enter the world. The game checks obstacles,
/// reservations and other local rules in [`Self::available`].
pub trait SpawnPoint {
    /// A position such as `Vec2` or `Vec3`.
    type Position: NormedVectorSpace<Scalar = f32>;
    /// A unique, stable key for breaking ties across copies of the game.
    type Key: Ord;

    /// Where the actor would appear.
    fn position(&self) -> Self::Position;
    /// Lower keys win ties.
    fn spawn_key(&self) -> Self::Key;
    /// Whether the point can be used now.
    fn available(&self) -> bool {
        true
    }
}

fn eligible<T: SpawnPoint>(points: &[T]) -> impl Iterator<Item = &T> {
    points.iter().filter(|p| p.available() && p.position().norm().is_finite())
}

/// Choose uniformly among available points in key order. An empty selection
/// leaves the random stream untouched.
pub fn random_spawn<'a, T: SpawnPoint>(points: &'a [T], rng: &mut Rng) -> Option<&'a T> {
    let mut choices: Vec<_> = eligible(points).collect();
    choices.sort_unstable_by_key(|p| p.spawn_key());
    (!choices.is_empty()).then(|| *rng.pick(&choices))
}

/// Find the available point closest to a checkpoint or other position.
pub fn nearest_spawn<T: SpawnPoint>(origin: T::Position, points: &[T]) -> Option<&T> {
    if !origin.norm().is_finite() {
        return None;
    }
    eligible(points)
        .map(|p| (p, (p.position() - origin).norm()))
        .min_by(|(a, x), (b, y)| x.total_cmp(y).then_with(|| a.spawn_key().cmp(&b.spawn_key())))
        .map(|(p, _)| p)
}

/// Maximize distance to the closest threat. Ignore nonfinite threats.
/// With no threats the first available point by key wins.
pub fn safest_spawn<'a, T: SpawnPoint>(points: &'a [T], threats: &[T::Position]) -> Option<&'a T> {
    eligible(points)
        .map(|p| {
            let at = p.position();
            let clearance = threats.iter().map(|&enemy| (at - enemy).norm()).fold(f32::INFINITY, f32::min);
            (p, clearance)
        })
        .min_by(|(a, x), (b, y)| y.total_cmp(x).then_with(|| a.spawn_key().cmp(&b.spawn_key())))
        .map(|(p, _)| p)
}

/// First available point by key belonging to the requested team.
pub fn team_spawn<T: SpawnPoint + TeamMember>(team: T::Team, points: &[T]) -> Option<&T> {
    eligible(points).filter(|p| p.team() == team).min_by_key(|p| p.spawn_key())
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::math::Vec2;

    #[derive(Clone, Copy)]
    struct Pad(u8, f32, bool);
    impl SpawnPoint for Pad {
        type Position = Vec2;
        type Key = u8;
        fn position(&self) -> Vec2 {
            Vec2::new(self.1, 0.)
        }
        fn spawn_key(&self) -> u8 {
            self.0
        }
        fn available(&self) -> bool {
            self.2
        }
    }
    impl TeamMember for Pad {
        type Team = u8;
        fn team(&self) -> u8 {
            self.0 % 2
        }
    }

    #[test]
    fn blocked_and_invalid_points_are_skipped_and_keys_break_ties() {
        let pads = [Pad(0, 0., false), Pad(1, f32::NAN, true), Pad(5, -5., true), Pad(2, 5., true), Pad(4, 10., true)];
        assert_eq!(team_spawn(1, &pads).unwrap().0, 5);
        assert_eq!(team_spawn(0, &pads).unwrap().0, 2);
        assert_eq!(nearest_spawn(Vec2::ZERO, &pads).unwrap().0, 2);
        assert_eq!(nearest_spawn(Vec2::X * 9., &pads).unwrap().0, 4);
        assert!(nearest_spawn(Vec2::NAN, &pads).is_none());
        assert_eq!(safest_spawn(&pads, &[]).unwrap().0, 2);
        assert_eq!(safest_spawn(&pads, &[Vec2::ZERO, Vec2::X * 10.]).unwrap().0, 2);
        assert_eq!(safest_spawn(&pads, &[Vec2::X * 3., Vec2::X * 10.]).unwrap().0, 5);
        let (mut a, mut b) = (Rng::new(42), Rng::new(42));
        assert!(random_spawn(&pads[..2], &mut a).is_none());
        let mut reversed = pads;
        reversed.reverse();
        for _ in 0..20 {
            let key = random_spawn(&pads, &mut a).unwrap().0;
            assert!(matches!(key, 2 | 4 | 5));
            assert_eq!(key, random_spawn(&reversed, &mut b).unwrap().0);
        }
    }
}
