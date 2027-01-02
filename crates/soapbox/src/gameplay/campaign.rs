//! Branching goals, experience and relationships in game-owned state.
use std::collections::BTreeMap;

/// A quest's active step or terminal outcome.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(any(feature = "multiplayer", feature = "save-games"), derive(serde::Serialize, serde::Deserialize))]
pub enum Quest<S> {
    /// Evaluated on each update.
    Active(S),
    /// Paid out and closed.
    Complete,
    /// Ended without a reward.
    Failed,
}

/// Decision for one step. A game can follow a different branch when an optional objective fails.
pub enum Decision<S, R> {
    /// Remain here.
    Wait,
    /// Continue at another step.
    Next(S),
    /// Close successfully with a one-time reward.
    Award(R),
    /// Close without a reward.
    Fail,
}

impl<S> Quest<S> {
    /// Evaluate at most one active step. Terminal quests never pay twice.
    pub fn advance<R>(&mut self, decide: impl FnOnce(&S) -> Decision<S, R>) -> Option<R> {
        let Self::Active(step) = self else { return None };
        match decide(step) {
            Decision::Wait => {}
            Decision::Next(s) => *self = Self::Active(s),
            Decision::Fail => *self = Self::Failed,
            Decision::Award(r) => {
                *self = Self::Complete;
                return Some(r);
            }
        }
        None
    }
}

/// Total experience and unspent skill points. Level one starts at zero.
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(any(feature = "multiplayer", feature = "save-games"), derive(serde::Serialize, serde::Deserialize))]
pub struct Experience {
    /// Lifetime experience earned.
    pub total: u64,
    /// One point earned for each level crossed.
    pub points: u32,
}
impl Experience {
    /// Cumulative thresholds for levels two onward, in strictly increasing order.
    pub fn level(&self, thresholds: &[u64]) -> usize {
        1 + thresholds.partition_point(|&n| n <= self.total)
    }
    /// Return the number of levels gained. Use the same thresholds throughout a campaign.
    pub fn gain(&mut self, amount: u64, thresholds: &[u64]) -> usize {
        let old = self.level(thresholds);
        self.total = self.total.saturating_add(amount);
        let gained = self.level(thresholds) - old;
        self.points = self.points.saturating_add(u32::try_from(gained).unwrap_or(u32::MAX));
        gained
    }
    /// Spend points on a game-defined unlock if affordable.
    pub fn spend(&mut self, cost: u32) -> bool {
        let Some(left) = self.points.checked_sub(cost) else { return false };
        self.points = left;
        true
    }
}

/// How a faction treats this actor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Relation {
    /// Opposed.
    Enemy,
    /// No special treatment.
    Neutral,
    /// Friendly.
    Ally,
}

/// One actor's standing with a faction. Store one per faction or directed pair.
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(any(feature = "multiplayer", feature = "save-games"), derive(serde::Serialize, serde::Deserialize))]
pub struct Reputation(pub i32);
impl Reputation {
    /// Apply a positive or negative change without wrapping.
    pub fn change(&mut self, amount: i32) {
        self.0 = self.0.saturating_add(amount)
    }
    /// Inclusive thresholds. Hostility takes priority if they overlap.
    pub fn relation(&self, enemy: i32, ally: i32) -> Relation {
        if self.0 <= enemy {
            Relation::Enemy
        } else if self.0 >= ally {
            Relation::Ally
        } else {
            Relation::Neutral
        }
    }
}

/// Per-observer threat indexed by stable actor key.
#[derive(Clone, Debug)]
pub struct Threat<K>(BTreeMap<K, u32>);
impl<K> Default for Threat<K> {
    fn default() -> Self {
        Self(BTreeMap::new())
    }
}
impl<K: Ord> Threat<K> {
    /// Record a stimulus such as damage or sustained sight.
    pub fn add(&mut self, actor: K, amount: u32) {
        if amount != 0 {
            let entry = self.0.entry(actor).or_default();
            *entry = entry.saturating_add(amount);
        }
    }
    /// Forget some threat, removing fully forgotten entries.
    pub fn decay(&mut self, amount: u32) {
        self.0.retain(|_, n| {
            *n = n.saturating_sub(amount);
            *n > 0
        });
    }
    /// Highest threat among eligible candidates. Smaller keys win ties,
    /// including when all candidates are new.
    pub fn select<T>(&self, candidates: impl IntoIterator<Item = T>, key: impl Fn(&T) -> K) -> Option<T> {
        candidates.into_iter().min_by_key(|t| {
            let k = key(t);
            (std::cmp::Reverse(self.0.get(&k).copied().unwrap_or_default()), k)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_branch_pays_once_and_levels_can_be_skipped() {
        let mut q = Quest::Active(0);
        let mut xp = Experience::default();
        for _ in 0..4 {
            if let Some(n) = q.advance(|&i| if i == 0 { Decision::Next(1) } else { Decision::Award(30) }) {
                assert_eq!(xp.gain(n, &[10, 25]), 2);
            }
        }
        assert_eq!(xp.total, 30);
        assert!(xp.spend(2));
        assert!(!xp.spend(1));
    }
    #[test]
    fn threat_expires_and_hidden_targets_are_ignored() {
        let mut t = Threat::default();
        t.add(2, 3);
        t.add(3, 10);
        assert_eq!(t.select([1, 2], |k| *k), Some(2));
        t.decay(3);
        assert_eq!(t.select([2, 1], |k| *k), Some(1));
    }
}
