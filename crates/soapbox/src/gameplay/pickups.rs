use super::{Targetable, nearest_target};
use bevy::math::NormedVectorSpace;

/// How an actor attempts to collect an object.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickupMode {
    /// Walking into range is enough.
    Automatic,
    /// The player requested the pickup.
    Manual,
}

/// Rules for taking a world object. Use a small view for an actor when
/// eligibility depends on several components, such as position and equipment.
pub trait PickupRule<A: Targetable> {
    /// The object's position.
    fn pickup_position(&self) -> A::Position;
    /// Maximum inclusive distance from the actor.
    fn pickup_radius(&self) -> f32;
    /// How collection is triggered.
    fn pickup_mode(&self) -> PickupMode;
    /// Check game rules such as a free slot or a former owner's temporary lockout.
    fn eligible(&self, actor: &A) -> bool;
}

/// Whether one actor can collect the object now. Use this for an individual
/// interaction and repeat the check on the host before granting it.
pub fn can_pick_up<A: Targetable>(rule: &impl PickupRule<A>, actor: &A, mode: PickupMode) -> bool {
    let radius = rule.pickup_radius();
    rule.pickup_mode() == mode
        && radius.is_finite()
        && radius >= 0.
        && actor.targetable()
        && rule.pickup_position().distance(actor.target_position()) <= radius
        && rule.eligible(actor)
}

/// Pick one eligible collector by distance, then stable actor key. For a
/// manual pickup pass only actors who requested this object in this tick.
pub fn pickup_winner<A: Targetable>(
    rule: &impl PickupRule<A>,
    mode: PickupMode,
    actors: impl IntoIterator<Item = A>,
) -> Option<A> {
    let radius = rule.pickup_radius();
    if rule.pickup_mode() != mode || !radius.is_finite() || radius < 0. {
        return None;
    }
    let origin = rule.pickup_position();
    nearest_target(origin, actors.into_iter().filter(|actor| rule.eligible(actor)))
        .filter(|actor| origin.distance(actor.target_position()) <= radius)
}

#[cfg(test)]
mod tests {
    use super::*;
    use PickupMode::*;
    use bevy::math::Vec2;

    #[derive(Clone, Copy, Debug, PartialEq)]
    struct Actor(u8, f32);
    impl Targetable for Actor {
        type Key = u8;
        type Position = Vec2;
        fn target_position(&self) -> Vec2 {
            Vec2::X * self.1
        }
        fn target_key(&self) -> u8 {
            self.0
        }
        fn targetable(&self) -> bool {
            self.0 != 0
        }
    }
    struct Drop(f32, Option<u8>);

    impl PickupRule<Actor> for Drop {
        fn pickup_position(&self) -> Vec2 {
            Vec2::X
        }
        fn pickup_radius(&self) -> f32 {
            self.0
        }
        fn pickup_mode(&self) -> PickupMode {
            Manual
        }
        fn eligible(&self, actor: &Actor) -> bool {
            Some(actor.0) != self.1
        }
    }

    #[test]
    fn only_eligible_requests_compete_at_the_inclusive_boundary() {
        let mut drop = Drop(2., Some(1));
        let actors = [Actor(0, 1.), Actor(1, 1.), Actor(4, -1.), Actor(3, 3.), Actor(2, 3.01)];
        for (actor, eligible) in actors.iter().zip([false, false, true, true, false]) {
            assert_eq!(can_pick_up(&drop, actor, Manual), eligible);
            assert_eq!(pickup_winner(&drop, Manual, [*actor]).is_some(), eligible);
            assert!(!can_pick_up(&drop, actor, Automatic));
        }
        assert_eq!(pickup_winner(&drop, Automatic, actors), None);
        assert_eq!(pickup_winner(&drop, Manual, actors), Some(actors[3]));
        assert_eq!(pickup_winner(&drop, Manual, actors.into_iter().rev()), Some(actors[3]));
        drop.1 = None;
        assert_eq!(pickup_winner(&drop, Manual, actors), Some(actors[1]));
        drop.0 = 0.;
        assert!(can_pick_up(&drop, &actors[1], Manual));
        assert_eq!(pickup_winner(&drop, Manual, actors), Some(actors[1]));
        for radius in [-1., f32::NAN, f32::INFINITY] {
            drop.0 = radius;
            assert!(!can_pick_up(&drop, &actors[1], Manual));
            assert_eq!(pickup_winner(&drop, Manual, actors), None);
        }
    }
}
