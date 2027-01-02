//! Hit points, target locks and magazine timing for fixed-tick rules, with no window or
//! physics dependency. Games choose targets, damage, fire rates and reserves.
//!
//! ```
//! use soapbox::prelude::*;
//!
//! let mut gun = Magazine::new(6);
//! let mut target = HitPoints::new(3);
//! if gun.fire(12) {
//!     assert!(!damage(&mut target, 1).killed);
//! }
//! assert_eq!(target.current(), 2);
//! assert_eq!(gun.charges(), 5);
//! ```

use crate::gameplay::{Damageable, HasCharges, HasHealth, HasProgress, count_fraction};
use bevy::prelude::{DetectChangesMut, Mut};
use serde::{Deserialize, Serialize};

/// Health in whole points. The game decides what happens at zero.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "SavedHealth")]
pub struct HitPoints {
    current: u32,
    max: u32,
}

#[derive(Deserialize)]
#[serde(rename = "HitPoints")]
struct SavedHealth {
    current: u32,
    max: u32,
}

impl TryFrom<SavedHealth> for HitPoints {
    type Error = &'static str;

    fn try_from(value: SavedHealth) -> Result<Self, Self::Error> {
        if value.current > value.max {
            return Err("health exceeds its maximum");
        }
        Ok(Self { current: value.current, max: value.max })
    }
}

impl HitPoints {
    /// Start at full health. A maximum of zero creates a permanently empty pool.
    pub fn new(max: u32) -> Self {
        Self { current: max, max }
    }

    /// Health left, including zero.
    pub fn current(&self) -> u32 {
        self.current
    }

    /// Health at full strength.
    pub fn maximum(&self) -> u32 {
        self.max
    }

    /// Restore a downed actor once. Returns false for living actors or no recovery.
    pub fn revive(&mut self, points: u32) -> bool {
        self.current == 0 && self.heal(points) > 0
    }

    /// Restore up to the maximum, even from zero. Return the points restored.
    pub fn heal(&mut self, points: u32) -> u32 {
        let added = points.min(self.max.saturating_sub(self.current));
        self.current += added;
        added
    }
}

impl HasHealth for HitPoints {
    fn health_fraction(&self) -> f32 {
        count_fraction(self.current, self.max)
    }
}

impl Damageable for HitPoints {
    type Damage = u32;
    fn apply_damage(&mut self, hit: u32) -> Option<u32> {
        let excess = hit.saturating_sub(self.current);
        self.current = self.current.saturating_sub(hit);
        (excess > 0).then_some(excess)
    }
}

/// Aim at one target for consecutive fixed ticks. Use a stable target ID
/// such as a player slot. Changing or losing the target discards the lock.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "SavedAim<K>")]
pub struct AimLock<K> {
    target: Option<K>,
    elapsed: u32,
    required: u32,
}

#[derive(Deserialize)]
#[serde(rename = "AimLock")]
struct SavedAim<K> {
    target: Option<K>,
    elapsed: u32,
    required: u32,
}

impl<K> TryFrom<SavedAim<K>> for AimLock<K> {
    type Error = &'static str;

    fn try_from(value: SavedAim<K>) -> Result<Self, Self::Error> {
        if value.elapsed >= value.required || value.target.is_some() != (value.elapsed > 0) {
            return Err("inconsistent aim timer or target");
        }
        Ok(Self { target: value.target, elapsed: value.elapsed, required: value.required })
    }
}

impl<K: Copy + Eq> AimLock<K> {
    /// Start without a target. Even an instant lock takes one observation.
    pub fn new(ticks: u32) -> Self {
        Self { target: None, elapsed: 0, required: ticks.max(1) }
    }

    /// Uninterrupted ticks required for a shot.
    pub fn required(&self) -> u32 {
        self.required
    }

    /// Ticks until a shot if sight holds. With no target this is the full delay.
    pub fn remaining(&self) -> u32 {
        self.required - self.elapsed
    }

    /// Like [`tick`](Self::tick), but leave Bevy's change tick alone when
    /// the lock stays idle. For a field, pass `guard.map_unchanged(|g| &mut g.aim)`.
    pub fn tick_tracked(mut lock: Mut<'_, Self>, target: Option<K>) -> Option<K> {
        let mut next = *lock;
        let shot = next.tick(target);
        lock.set_if_neq(next);
        shot
    }

    /// Ticks already spent on this lock, zero after a shot or loss of sight.
    pub fn elapsed(&self) -> u32 {
        self.elapsed
    }

    /// Observe the current target or pass `None` when sight is blocked.
    /// Return the target on the firing tick and start a fresh lock.
    pub fn tick(&mut self, target: Option<K>) -> Option<K> {
        if self.target != target {
            self.target = target;
            self.elapsed = 0;
        }
        let key = target?;
        self.elapsed = self.elapsed.saturating_add(1);
        if self.elapsed >= self.required {
            self.target = None;
            self.elapsed = 0;
            Some(key)
        } else {
            None
        }
    }
}

/// A magazine with independent firing and reload timers. Use [`HasCharges`]
/// to inspect the ammunition or supply a partial refill.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "SavedMagazine")]
pub struct Magazine {
    rounds: u32,
    capacity: u32,
    cooldown: u32,
    reload: u32,
    reload_duration: u32,
}

#[derive(Deserialize)]
#[serde(rename = "Magazine")]
struct SavedMagazine {
    rounds: u32,
    capacity: u32,
    cooldown: u32,
    reload: u32,
    reload_duration: u32,
}

impl TryFrom<SavedMagazine> for Magazine {
    type Error = &'static str;

    fn try_from(value: SavedMagazine) -> Result<Self, Self::Error> {
        let SavedMagazine { rounds, capacity, cooldown, reload, reload_duration } = value;
        if rounds > capacity {
            return Err("rounds exceed magazine capacity");
        }
        if reload > reload_duration {
            return Err("reload exceeds its duration");
        }
        Ok(Self { rounds, capacity, cooldown, reload, reload_duration })
    }
}

impl Magazine {
    /// Start fully loaded. A capacity of zero disables firing.
    pub fn new(capacity: u32) -> Self {
        Self { rounds: capacity, capacity, cooldown: 0, reload: 0, reload_duration: 0 }
    }

    /// Advance once before processing fire and reload requests on each fixed tick.
    pub fn tick(&mut self) {
        self.cooldown = self.cooldown.saturating_sub(1);
        if self.reload > 0 {
            self.reload -= 1;
            if self.reload == 0 {
                self.refill();
            }
        }
    }

    /// Fire one round if loaded and ready. Wait `interval` ticks before the
    /// next shot. Zero permits multiple shots on the same tick.
    pub fn fire(&mut self, interval: u32) -> bool {
        if self.cooldown > 0 || self.reload > 0 || !self.try_consume(1) {
            return false;
        }
        self.cooldown = interval;
        true
    }

    /// Start a full refill, or refill immediately for zero ticks. A full
    /// magazine or a reload already in progress rejects the request.
    /// Reloading never shortens the delay between shots.
    pub fn reload(&mut self, ticks: u32) -> bool {
        if self.is_full() || self.reload > 0 {
            return false;
        }
        self.reload_duration = ticks;
        self.reload = ticks;
        if ticks == 0 {
            self.refill();
        }
        true
    }

    /// Duration of the most recent accepted reload, or zero before the first.
    pub fn reload_duration(&self) -> u32 {
        self.reload_duration
    }

    /// Ticks until the reload completes, or zero if not reloading.
    pub fn reload_remaining(&self) -> u32 {
        self.reload
    }

    /// Ticks left in the firing interval, independent of the reload timer.
    pub fn cooldown(&self) -> u32 {
        self.cooldown
    }
}

/// Progress through the current reload. An idle weapon reports completion
/// even when its magazine is partly empty or its firing delay is active.
impl HasProgress for Magazine {
    fn progress(&self) -> f32 {
        if self.reload == 0 {
            return 1.;
        }
        count_fraction(self.reload_duration - self.reload, self.reload_duration)
    }

    fn percent(&self) -> u8 {
        if self.reload == 0 {
            return 100;
        }
        let elapsed = self.reload_duration - self.reload;
        (u64::from(elapsed) * 100 / u64::from(self.reload_duration)) as u8
    }
}

impl HasCharges for Magazine {
    fn charges(&self) -> u32 {
        self.rounds
    }
    fn capacity(&self) -> u32 {
        self.capacity
    }
    fn set_charges(&mut self, rounds: u32) {
        self.rounds = rounds.min(self.capacity);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::damage;

    #[test]
    fn mid_reload_and_lock_progress_survive_a_round_trip() {
        let mut gun = Magazine::new(6);
        let saved = serde_json::to_string(&gun).unwrap();
        assert_eq!(serde_json::from_str::<Magazine>(&saved).unwrap(), gun);
        assert!(gun.is_complete());
        assert_eq!(gun.progress(), 1.);
        assert!(gun.fire(2));
        assert!(gun.reload(4));
        assert_eq!(gun.percent(), 0);
        assert_eq!(gun.progress(), 0.);
        gun.tick();
        assert!(!gun.reload(10));
        assert_eq!((gun.reload_duration(), gun.percent()), (4, 25));
        assert_eq!(gun.progress(), 0.25);
        let mut lock = AimLock::new(3);
        lock.tick(Some(1_u8));
        assert_eq!((lock.required(), lock.remaining()), (3, 2));
        let saved = serde_json::to_string(&(gun, lock, HitPoints::new(5))).unwrap();
        let restored: (Magazine, AimLock<u8>, HitPoints) = serde_json::from_str(&saved).unwrap();
        assert_eq!(restored, (gun, lock, HitPoints::new(5)));
        for percent in [50, 75, 100] {
            gun.tick();
            assert_eq!(gun.percent(), percent);
            assert_eq!(gun.is_complete(), percent == 100);
        }
    }

    #[test]
    fn even_the_longest_reload_stays_below_one_hundred_percent_until_the_last_tick() {
        let mut gun = Magazine::new(1);
        assert!(gun.fire(0));
        assert!(gun.reload(u32::MAX));
        gun.reload = 1;
        assert!(!gun.is_complete());
        assert_eq!(gun.percent(), 99);
        gun.tick();
        assert!(gun.is_complete());
        assert_eq!(gun.percent(), 100);
    }

    #[test]
    fn tracked_aim_marks_progress_but_leaves_an_idle_component_unchanged() {
        use bevy::prelude::{Component, DetectChanges, World};
        #[derive(Component)]
        struct Observer(AimLock<u8>);
        let mut world = World::new();
        let mut entity = world.spawn(Observer(AimLock::new(2)));
        let mut aim = entity.get_mut::<Observer>().unwrap().map_unchanged(|o| &mut o.0);
        aim.set_last_changed(aim.last_run());
        assert_eq!(AimLock::tick_tracked(aim.reborrow(), None), None);
        assert!(!aim.is_changed());
        assert_eq!(AimLock::tick_tracked(aim.reborrow(), Some(3)), None);
        assert!(aim.is_changed());
        assert_eq!(AimLock::tick_tracked(aim, Some(3)), Some(3));
    }

    #[test]
    fn loading_rejects_impossible_counts_and_timers() {
        use serde_json::{from_value, json};
        assert!(from_value::<HitPoints>(json!({"current":5,"max":4})).is_err());
        for (rounds, reload) in [(7, 1), (5, 4)] {
            assert!(
                from_value::<Magazine>(
                    json!({"rounds":rounds, "capacity":6, "cooldown":0, "reload":reload, "reload_duration":3})
                )
                .is_err()
            );
        }
        for (target, elapsed, required) in [(None, 0, 0), (None, 1, 3), (Some(1), 0, 2), (Some(1), 3, 3)] {
            assert!(from_value::<AimLock<u8>>(json!({"target":target,"elapsed":elapsed,"required":required})).is_err());
        }
    }

    #[test]
    fn losing_one_point_from_a_large_pool_allows_healing() {
        let mut hp = HitPoints::new(u32::MAX);
        damage(&mut hp, 1);
        assert!(hp.is_injured());
        assert_eq!(hp.heal(1), 1);
        assert!(!hp.is_injured());
    }

    #[test]
    fn damage_reports_only_the_first_knockout_and_healing_caps_at_full() {
        let mut hp = HitPoints::new(4);
        assert!(!damage(&mut hp, 2).killed);
        assert_eq!(hp.health_fraction(), 0.5);
        let hit = damage(&mut hp, 5);
        assert!(hit.killed);
        assert_eq!(hit.overkill, Some(3));
        assert!(!damage(&mut hp, 1).killed);
        assert_eq!(hp.heal(2), 2);
        assert_eq!(hp.heal(u32::MAX), 2);
        assert_eq!(hp.current(), hp.maximum());
        let exact = damage(&mut hp, 4);
        assert!(exact.killed);
        assert_eq!(exact.overkill, None);
        assert!(HitPoints::new(0).is_dead());
    }

    #[test]
    fn changing_targets_or_losing_sight_restarts_the_full_aim_time() {
        let mut aim = AimLock::new(2);
        let seen = [Some(1), Some(2), None, Some(2), Some(2), Some(2), Some(2)];
        assert_eq!(seen.map(|id| aim.tick(id)), [None, None, None, None, Some(2), None, Some(2)]);
        assert_eq!(aim.elapsed(), 0);
        assert_eq!(aim.tick(Some(1)), None);
        assert_eq!(aim.elapsed(), 1);
        assert_eq!(AimLock::new(0).tick(Some(1)), Some(1));
    }

    #[test]
    fn reload_and_fire_delays_end_on_their_own_ticks() {
        let mut gun = Magazine::new(2);
        gun.tick();
        gun.set_charges(u32::MAX);
        assert_eq!((gun.charges(), gun.capacity()), (2, 2));
        assert!(!gun.reload(2));
        assert!(gun.fire(3));
        assert!(gun.reload(2));
        gun.tick();
        assert_eq!((gun.charges(), gun.reload_remaining(), gun.cooldown()), (1, 1, 2));
        assert!(!gun.reload(9));
        assert!(!gun.fire(9));
        gun.tick();
        assert_eq!((gun.charges(), gun.reload_remaining(), gun.cooldown()), (2, 0, 1));
        assert!(!gun.fire(9));
        gun.tick();
        assert!(gun.fire(0));
        assert!(gun.reload(2));
        assert!(!gun.fire(0));
        gun.tick();
        assert!(!gun.fire(0));
        gun.tick();
        assert!(gun.fire(0));
        assert!(gun.fire(0));
        assert!(!gun.fire(0));
        assert!(gun.reload(0));
        assert!(gun.is_full());
        assert!(!Magazine::new(0).fire(0));
    }
}
