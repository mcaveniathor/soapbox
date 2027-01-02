//! Objectives and encounters. Advance once per fixed tick on the host.

/// A zone defended by its owner while another side builds up a claim.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(any(feature = "multiplayer", feature = "save-games"), derive(serde::Serialize, serde::Deserialize))]
pub struct CapturePoint<K> {
    /// Last side to capture the zone.
    pub owner: Option<K>,
    /// Side currently attempting a takeover.
    pub challenger: Option<K>,
    /// Work towards the takeover.
    pub progress: u32,
    /// Opposing sides are both present.
    pub contested: bool,
}
impl<K: Copy + Eq> CapturePoint<K> {
    /// Sum the rates of one side. Opponents freeze progress. Empty or defended
    /// zones lose progress. A new challenger starts from zero. Returns a new owner once.
    pub fn advance(&mut self, occupants: impl IntoIterator<Item = (K, u32)>, required: u32, decay: u32) -> Option<K> {
        let mut side = None;
        let mut speed = 0u32;
        self.contested = false;
        for (key, rate) in occupants {
            if side.is_some_and(|s| s != key) {
                self.contested = true;
                return None;
            }
            side = Some(key);
            speed = speed.saturating_add(rate);
        }
        if side.is_none() || side == self.owner {
            self.progress = self.progress.saturating_sub(decay);
            if self.progress == 0 {
                self.challenger = None
            }
            return None;
        }
        if side != self.challenger {
            self.challenger = side;
            self.progress = 0;
        }
        self.progress = self.progress.saturating_add(speed);
        if self.progress < required.max(1) {
            return None;
        }
        self.owner = side;
        self.challenger = None;
        self.progress = 0;
        side
    }
}

/// Continuous evacuation timer. Completion is permanent until reset.
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(any(feature = "multiplayer", feature = "save-games"), derive(serde::Serialize, serde::Deserialize))]
pub struct Extraction {
    /// Uninterrupted time in the zone.
    pub elapsed: u32,
    /// The party has escaped.
    pub escaped: bool,
}
impl Extraction {
    /// Pass the number present, required party size, cargo readiness and opposition.
    /// Leaving early resets the timer. Returns true only on departure.
    pub fn advance(&mut self, present: usize, required: usize, loaded: bool, contested: bool, duration: u32) -> bool {
        if self.escaped {
            return false;
        }
        if present == 0 || present < required || !loaded || contested {
            self.elapsed = 0;
            return false;
        }
        self.elapsed = self.elapsed.saturating_add(1);
        self.escaped = self.elapsed >= duration;
        self.escaped
    }
}

/// Accumulated exposure. At the limit each further hazardous tick counts as
/// dangerous. Use periodic to apply damage at the game's chosen interval.
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(any(feature = "multiplayer", feature = "save-games"), derive(serde::Serialize, serde::Deserialize))]
pub struct Exposure(pub u32);
impl Exposure {
    /// Resistance offsets incoming exposure. Safe ticks let the actor recover.
    pub fn advance(&mut self, incoming: u32, resistance: u32, recovery: u32, limit: u32) -> bool {
        let dose = incoming.saturating_sub(resistance);
        self.0 = if dose == 0 { self.0.saturating_sub(recovery) } else { self.0.saturating_add(dose) }.min(limit);
        dose > 0 && self.0 >= limit
    }
}

/// Wave index and time left until reinforcements.
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(any(feature = "multiplayer", feature = "save-games"), derive(serde::Serialize, serde::Deserialize))]
pub struct Encounter {
    /// Number of waves already issued.
    pub issued: usize,
    /// Intermission ticks remaining.
    pub wait: u32,
    /// All waves cleared.
    pub finished: bool,
}
impl Encounter {
    /// Return the next spawn budget once. Clear a wave before the intermission
    /// counts down. Use the same list throughout an encounter.
    pub fn advance(&mut self, budgets: &[u32], alive: usize, intermission: u32) -> Option<u32> {
        if self.finished || alive != 0 {
            return None;
        }
        let Some(&budget) = budgets.get(self.issued) else {
            self.finished = true;
            self.wait = 0;
            return None;
        };
        if self.wait > 0 {
            self.wait -= 1;
            return None;
        }
        self.issued += 1;
        self.wait = intermission;
        Some(budget)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_contest_freezes_both_sides_and_an_empty_zone_decays() {
        let mut p = CapturePoint::default();
        p.advance([(1, 2)], 3, 1);
        p.advance([(2, 1), (1, 2)], 3, 1);
        assert!(p.contested);
        assert_eq!(p.progress, 2);
        p.advance([], 3, 1);
        assert_eq!(p.advance([(1, 1), (1, 1)], 3, 1), Some(1));
        assert_eq!(p.advance([(1, 3)], 3, 1), None);
    }
    #[test]
    fn extraction_requires_continuous_safe_occupancy() {
        let mut e = Extraction::default();
        for (present, loaded, blocked) in [(1, true, false), (2, false, false), (2, true, true)] {
            assert!(!e.advance(2, 2, true, false, 2));
            assert!(!e.advance(present, 2, loaded, blocked, 2));
            assert_eq!(e.elapsed, 0);
        }
        assert!(e.advance(2, 2, true, false, 1));
        assert!(!e.advance(2, 2, true, false, 1));
    }
    #[test]
    fn waves_wait_for_survivors_and_then_the_break() {
        let mut e = Encounter::default();
        let mut tick = |alive| e.advance(&[3, 5], alive, 1);
        assert_eq!(tick(0), Some(3));
        assert_eq!(tick(1), None);
        assert_eq!(tick(0), None);
        assert_eq!(tick(0), Some(5));
        assert_eq!(tick(0), None);
        assert!(e.finished);
    }
}
