//! Limited-use abilities and temporary effects for fixed-tick games. Keep the
//! ability on the actor and the effects on the recipients. A game can choose
//! its own targets in 2D or 3D, including the actor.
//!
//! ```
//! use soapbox::prelude::*;
//!
//! let mut shield = AbilityCharges::new(2, 30);
//! let mut effects = Vec::new();
//! assert!(shield.try_activate(|| {
//!     apply_effect(&mut effects, TimedEffect::new("shield", 8, Stacking::Ignore))
//! }));
//! assert_eq!(shield.charges(), 1);
//! assert_eq!(shield.remaining(), 30);
//! tick_effects(&mut effects);
//! assert_eq!(effects[0].ticks_left(), 7);
//! ```

use crate::gameplay::{HasCharges, HasCooldown, HasLifetime, Stacking, StatusEffect};
use serde::{Deserialize, Serialize};

/// A supply of uses sharing one cooldown. Use [`HasCharges`] for refills
/// and [`HasCooldown`] to display the delay. Refilling preserves the delay.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "SavedAbility")]
pub struct AbilityCharges {
    capacity: u32,
    charges: u32,
    duration: u32,
    remaining: u32,
}

#[derive(Deserialize)]
#[serde(rename = "AbilityCharges")]
struct SavedAbility {
    capacity: u32,
    charges: u32,
    duration: u32,
    remaining: u32,
}

impl TryFrom<SavedAbility> for AbilityCharges {
    type Error = &'static str;
    fn try_from(value: SavedAbility) -> Result<Self, Self::Error> {
        let SavedAbility { capacity, charges, duration, remaining } = value;
        if charges > capacity || remaining > duration {
            return Err("ability charges or cooldown exceed their limits");
        }
        Ok(Self { capacity, charges, duration, remaining })
    }
}

impl AbilityCharges {
    /// Start fully charged. A zero capacity disables the ability. A zero
    /// cooldown permits consecutive uses on the same tick.
    pub fn new(capacity: u32, cooldown: u32) -> Self {
        Self { capacity, charges: capacity, duration: cooldown, remaining: 0 }
    }

    /// Count down once before handling activation requests on each fixed tick.
    pub fn tick(&mut self) {
        self.remaining = self.remaining.saturating_sub(1);
    }

    /// Whether the ability has a charge and its cooldown has ended.
    pub fn available(&self) -> bool {
        !self.is_empty() && self.ready()
    }

    /// Run the action only when available. Return true and spend one charge
    /// only if the action reports success. The caller owns any side effects
    /// of the action, including on failure.
    pub fn try_activate(&mut self, action: impl FnOnce() -> bool) -> bool {
        if !self.available() || !action() {
            return false;
        }
        self.charges -= 1;
        self.restart();
        true
    }

    /// Apply one activation to a group. Visit every candidate once, in input
    /// order, and return the number helped. Supply distinct candidates and
    /// return true for each one affected. A total miss costs nothing.
    pub fn activate_for<T>(&mut self, targets: impl IntoIterator<Item = T>, mut apply: impl FnMut(T) -> bool) -> usize {
        let mut count = 0;
        self.try_activate(|| {
            for target in targets {
                if apply(target) {
                    count += 1;
                }
            }
            count > 0
        });
        count
    }
}

impl HasCharges for AbilityCharges {
    fn capacity(&self) -> u32 {
        self.capacity
    }
    fn charges(&self) -> u32 {
        self.charges
    }
    fn set_charges(&mut self, amount: u32) {
        self.charges = amount.min(self.capacity);
    }
}

impl HasCooldown for AbilityCharges {
    fn remaining(&self) -> u32 {
        self.remaining
    }
    fn duration(&self) -> u32 {
        self.duration
    }
    fn set_remaining(&mut self, ticks: u32) {
        self.remaining = ticks.min(self.duration);
    }
}

/// A game-defined effect with a lifetime and a stacking rule. Use the same
/// stacking rule for every instance of a kind. Apply with [`crate::gameplay::apply_effect`]
/// and advance the active list with [`crate::gameplay::tick_effects`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimedEffect<K> {
    kind: K,
    ticks: u32,
    stacking: Stacking,
}

impl<K> TimedEffect<K> {
    /// Create an effect lasting this many fixed ticks. Zero starts expired.
    pub fn new(kind: K, ticks: u32, stacking: Stacking) -> Self {
        Self { kind, ticks, stacking }
    }
}

impl<K> HasLifetime for TimedEffect<K> {
    fn ticks_left(&self) -> u32 {
        self.ticks
    }
    fn set_ticks_left(&mut self, ticks: u32) {
        self.ticks = ticks;
    }
}

impl<K: Clone + Eq> StatusEffect for TimedEffect<K> {
    type Kind = K;
    fn kind(&self) -> K {
        self.kind.clone()
    }
    fn stacking(&self) -> Stacking {
        self.stacking
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::{apply_effect, tick_effects};
    use serde_json::{from_value, json, to_value};

    #[test]
    fn the_last_tick_of_a_long_cooldown_still_blocks_activation() {
        let mut ability = AbilityCharges::new(1, u32::MAX);
        ability.set_remaining(1);
        assert!(ability.cooldown_progress() < 1.);
        assert!(!ability.available());
        ability.tick();
        assert_eq!(ability.cooldown_progress(), 1.);
        assert!(ability.available());
    }

    #[test]
    fn a_miss_costs_nothing_and_a_hit_blocks_retries_until_the_exact_tick() {
        let mut ability = AbilityCharges::new(2, 3);
        assert!(!ability.try_activate(|| false));
        assert_eq!(ability, AbilityCharges::new(2, 3));
        assert!(ability.try_activate(|| true));
        assert_eq!((ability.charges(), ability.duration()), (1, 3));
        for left in [3, 2, 1] {
            assert!(!ability.try_activate(|| panic!("still cooling down")));
            assert_eq!(ability.remaining(), left);
            ability.tick();
        }
        assert!(ability.try_activate(|| true));
        assert!(ability.is_empty());
        ability.refill();
        assert_eq!((ability.capacity(), ability.charges()), (2, 2));
        assert_eq!(ability.remaining(), 3);
        assert!(!ability.available());
        ability.set_remaining(u32::MAX);
        ability.set_charges(u32::MAX);
        assert_eq!((ability.charges(), ability.remaining()), (2, 3));
    }

    #[test]
    fn group_actions_cost_one_charge_only_when_someone_benefits() {
        let mut ability = AbilityCharges::new(3, 5);
        let mut health = [1, 0, 2];
        assert_eq!(ability.activate_for(&mut health, |_| false), 0);
        assert_eq!(ability, AbilityCharges::new(3, 5));
        assert_eq!(
            ability.activate_for(&mut health, |hp| {
                if *hp == 0 {
                    return false;
                }
                *hp += 1;
                true
            }),
            2
        );
        assert_eq!(health, [2, 0, 3]);
        assert_eq!((ability.charges(), ability.remaining()), (2, 5));
        assert_eq!(ability.activate_for(health, |_| panic!("cooldown")), 0);
    }

    #[test]
    fn an_instant_ability_still_needs_a_charge() {
        let mut ability = AbilityCharges::new(2, 0);
        ability.tick();
        assert!(ability.try_activate(|| true));
        assert!(ability.try_activate(|| true));
        assert!(!ability.try_activate(|| panic!("empty")));
        assert!(!AbilityCharges::new(0, 3).available());
    }

    #[test]
    fn effects_keep_independent_timers_and_stacking_rules_across_a_save() {
        let mut effects = Vec::new();
        let short = TimedEffect::new(1, 1, Stacking::Ignore);
        let long = TimedEffect::new(2, 2, Stacking::Extend);
        assert!(apply_effect(&mut effects, short));
        assert!(apply_effect(&mut effects, long));
        let mut restored: Vec<TimedEffect<i32>> = from_value(to_value(&effects).unwrap()).unwrap();
        assert!(!apply_effect(&mut restored, short));
        assert!(apply_effect(&mut restored, long));
        tick_effects(&mut restored);
        assert_eq!(restored, [TimedEffect::new(2, 3, Stacking::Extend)]);
    }

    #[test]
    fn saved_abilities_accept_boundaries_and_reject_excess_charges_or_time() {
        let mut ability = AbilityCharges::new(3, 64);
        for _ in 0..2 {
            assert_eq!(from_value::<AbilityCharges>(to_value(ability).unwrap()).unwrap(), ability);
            ability.try_activate(|| true);
        }
        for (charges, remaining) in [(4, 0), (1, 65)] {
            assert!(
                from_value::<AbilityCharges>(json!({
                    "capacity":3, "charges":charges, "duration":64, "remaining":remaining
                }))
                .is_err()
            );
        }
    }
}
