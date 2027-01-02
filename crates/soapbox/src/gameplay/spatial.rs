use bevy::math::{NormedVectorSpace, VectorSpace};

use super::{HasHealth, TeamMember};

/// Movement requested by a player or bot in two or three dimensions.
pub trait MovementInput {
    /// A vector such as `Vec2` or `Vec3`.
    type Direction: NormedVectorSpace<Scalar = f32>;

    /// Raw input, before checking its length.
    fn direction(&self) -> Self::Direction;

    /// Limit the direction to unit length, preserving partial stick input.
    /// An invalid length, including overflow, gives no movement.
    fn limited_direction(&self) -> Self::Direction {
        let direction = self.direction();
        let length = direction.norm();
        if length.is_finite() { direction / length.max(1.) } else { Self::Direction::ZERO }
    }

    /// Velocity at the given maximum speed. Negative or nonfinite speeds stop movement.
    fn velocity(&self, speed: f32) -> Self::Direction {
        if speed.is_finite() && speed > 0. { self.limited_direction() * speed } else { Self::Direction::ZERO }
    }

    /// Movement for one fixed tick. Add to a game position before applying
    /// the level bounds. For physics bodies use [`Self::velocity`] instead.
    fn displacement(&self, speed: f32, seconds: f32) -> Self::Direction {
        if seconds.is_finite() && seconds > 0. { self.velocity(speed * seconds) } else { Self::Direction::ZERO }
    }
}

/// A candidate for aiming, following or healing. A small view can combine
/// fields from several components without adding another component.
pub trait Targetable {
    /// A position in the same coordinates as the search origin.
    type Position: NormedVectorSpace<Scalar = f32>;
    /// A unique, stable tie breaker such as a player's slot.
    type Key: Ord;

    /// Where to aim or measure distance.
    fn target_position(&self) -> Self::Position;

    /// Lower keys win ties, independent of query order.
    fn target_key(&self) -> Self::Key;

    /// Whether searches should include this target now.
    fn targetable(&self) -> bool {
        true
    }
}

// Bevy queries yield references. Bots can also construct candidates by value.
impl<T: Targetable + ?Sized> Targetable for &T {
    type Position = T::Position;
    type Key = T::Key;

    fn target_position(&self) -> Self::Position {
        T::target_position(self)
    }

    fn target_key(&self) -> Self::Key {
        T::target_key(self)
    }

    fn targetable(&self) -> bool {
        T::targetable(self)
    }
}

fn distances<T: Targetable>(
    origin: T::Position,
    targets: impl IntoIterator<Item = T>,
) -> impl Iterator<Item = (T, f32)> {
    targets.into_iter().filter(|t| t.targetable()).filter_map(move |target| {
        let distance = origin.distance(target.target_position());
        distance.is_finite().then_some((target, distance))
    })
}

/// Eligible targets within the inclusive radius, in input order. A negative
/// or nonfinite radius matches nothing.
pub fn targets_in_range<T: Targetable>(
    origin: T::Position,
    radius: f32,
    targets: impl IntoIterator<Item = T>,
) -> impl Iterator<Item = T> {
    distances(origin, targets).filter_map(move |(target, d)| (radius.is_finite() && d <= radius).then_some(target))
}

/// The nearest eligible target at a finite distance. Exclude the seeker
/// from the candidates if it should never target itself.
pub fn nearest_target<T: Targetable>(origin: T::Position, targets: impl IntoIterator<Item = T>) -> Option<T> {
    distances(origin, targets)
        .min_by(|(a, left), (b, right)| left.total_cmp(right).then_with(|| a.target_key().cmp(&b.target_key())))
        .map(|(target, _)| target)
}

/// Find the closest eligible member of another team in a query of targets and teams.
pub fn nearest_enemy<'a, T: Targetable, M: TeamMember + 'a>(
    origin: T::Position,
    team: M::Team,
    entries: impl IntoIterator<Item = (T, &'a M)>,
) -> Option<T> {
    nearest_target(origin, entries.into_iter().filter(|(_, member)| member.team() != team).map(|(target, _)| target))
}

/// Find a living, injured ally for healing. The lowest health fraction
/// wins, then the lower target key. Exclude the healer to prevent self-healing.
pub fn lowest_health_ally<'a, T: Targetable, M: TeamMember + 'a, H: HasHealth + 'a>(
    team: M::Team,
    entries: impl IntoIterator<Item = (T, &'a M, &'a H)>,
) -> Option<T> {
    entries
        .into_iter()
        .filter(|(target, member, health)| {
            target.targetable() && member.team() == team && !health.is_dead() && health.is_injured()
        })
        .min_by(|(a, _, left), (b, _, right)| {
            left.health_fraction().total_cmp(&right.health_fraction()).then_with(|| a.target_key().cmp(&b.target_key()))
        })
        .map(|(target, _, _)| target)
}

/// Select the closest eligible candidate in range with a clear line of sight.
/// Supply a stable unique key for ties. Filter out ineligible actors first.
pub fn nearest_visible<P: NormedVectorSpace<Scalar = f32>, T, K: Ord>(
    origin: P,
    radius: f32,
    candidates: impl IntoIterator<Item = T>,
    describe: impl Fn(&T) -> (P, K),
    clear: impl Fn(P, P) -> bool,
) -> Option<T> {
    if !radius.is_finite() || radius < 0. {
        return None;
    }
    candidates
        .into_iter()
        .filter_map(|t| {
            let (at, key) = describe(&t);
            let d = origin.distance(at);
            (d <= radius && clear(origin, at)).then_some((t, d, key))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1).then_with(|| a.2.cmp(&b.2)))
        .map(|v| v.0)
}
#[cfg(test)]
mod tests {
    use super::*;
    use bevy::math::{Vec2, Vec3};

    #[test]
    fn visibility_checks_skip_distant_candidates_and_break_ties_by_key() {
        let targets = [(Vec2::X, 9), (Vec2::Y, 2), (Vec2::ZERO, 1), (Vec2::X * 2., 0)];
        let chosen = nearest_visible(
            Vec2::ZERO,
            1.,
            targets,
            |t| *t,
            |_, p| {
                assert!(p.length() <= 1.);
                p != Vec2::ZERO
            },
        );
        assert_eq!(chosen, Some((Vec2::Y, 2)));
    }

    struct Stick(Vec3);

    impl MovementInput for Stick {
        type Direction = Vec3;

        fn direction(&self) -> Vec3 {
            self.0
        }
    }

    #[test]
    fn movement_preserves_partial_input_and_limits_diagonal_speed() {
        assert_eq!(Stick(Vec3::ZERO).velocity(8.), Vec3::ZERO);
        assert_eq!(Stick(Vec3::Z * 0.5).displacement(8., 0.25), Vec3::Z);
        let diagonal = Stick(Vec3::new(3., 0., -4.));
        assert_eq!(diagonal.velocity(5.), diagonal.0);
        for bad in [f32::INFINITY, f32::NAN, f32::NEG_INFINITY, -1.] {
            assert_eq!(diagonal.velocity(bad), Vec3::ZERO);
            assert_eq!(diagonal.displacement(2., bad), Vec3::ZERO);
        }
        for bad in [f32::MAX, f32::INFINITY, f32::NAN] {
            assert_eq!(Stick(Vec3::splat(bad)).limited_direction(), Vec3::ZERO);
        }
    }

    struct Mark(u8, Vec2);

    impl Targetable for Mark {
        type Position = Vec2;
        type Key = u8;

        fn target_position(&self) -> Vec2 {
            self.1
        }

        fn target_key(&self) -> u8 {
            self.0
        }

        fn targetable(&self) -> bool {
            self.0 != 0
        }
    }

    #[test]
    fn nearby_targets_must_be_visible_and_finite_and_ties_use_stable_keys() {
        let marks =
            [Mark(0, Vec2::ZERO), Mark(1, Vec2::NAN), Mark(2, Vec2::X * 1.01), Mark(4, Vec2::Y), Mark(3, Vec2::X)];
        assert_eq!(nearest_target(Vec2::ZERO, &marks).unwrap().0, 3);
        assert_eq!(nearest_target(Vec2::ZERO, marks.iter().rev()).unwrap().0, 3);
        assert!(nearest_target(Vec2::ZERO, &marks[..2]).is_none());
        let keys = |radius| targets_in_range(Vec2::ZERO, radius, &marks).map(|m| m.0).collect::<Vec<_>>();
        assert_eq!(keys(1.), [4, 3]);
        for radius in [0.99, -1., f32::NAN, f32::INFINITY] {
            assert!(keys(radius).is_empty());
        }
    }

    struct Team(u8);
    impl TeamMember for Team {
        type Team = u8;

        fn team(&self) -> u8 {
            self.0
        }
    }

    struct Hull(f32);
    impl HasHealth for Hull {
        fn health_fraction(&self) -> f32 {
            self.0
        }
    }

    #[test]
    fn targeting_respects_teams_and_healing_skips_dead_and_full_allies() {
        let crew = [
            (&Mark(1, Vec2::ZERO), &Team(1), &Hull(0.)),
            (&Mark(2, Vec2::X), &Team(1), &Hull(0.8)),
            (&Mark(3, Vec2::Y * 2.), &Team(2), &Hull(0.2)),
            (&Mark(5, Vec2::Y), &Team(1), &Hull(0.5)),
            (&Mark(4, Vec2::X), &Team(1), &Hull(0.5)),
            (&Mark(0, Vec2::Y), &Team(1), &Hull(0.1)),
        ];
        let enemies = crew.map(|(target, side, _)| (target, side));
        assert_eq!(nearest_enemy(Vec2::ZERO, 1, enemies).unwrap().0, 3);
        assert!(nearest_enemy(Vec2::ZERO, 1, [enemies[0]]).is_none());
        assert_eq!(lowest_health_ally(1, crew).unwrap().0, 4);
        assert!(lowest_health_ally(1, [(&Mark(1, Vec2::ZERO), &Team(1), &Hull(1.))]).is_none());
    }
}
