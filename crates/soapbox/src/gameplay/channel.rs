//! Keep a target while a player performs an uninterrupted action.

/// A single active interaction. Use a stable key for the other participant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(any(feature = "multiplayer", feature = "save-games"), derive(serde::Serialize, serde::Deserialize))]
pub struct Channel<K> {
    target: K,
    elapsed: u32,
    duration: u32,
}

impl<K> Channel<K> {
    /// Start a channel. Even an immediate action needs one valid tick.
    pub fn new(target: K, duration: u32) -> Self {
        Self { target, elapsed: 0, duration: duration.max(1) }
    }
    /// Who or what is being acted on.
    pub fn target(&self) -> &K {
        &self.target
    }
    /// Fraction of uninterrupted work completed.
    pub fn progress(&self) -> f32 {
        super::count_fraction(self.elapsed, self.duration)
    }
    /// Check reach, input and other requirements before advancing. Clears the
    /// channel on interruption or completion and returns only completed targets.
    pub fn advance(active: &mut Option<Self>, valid: impl FnOnce(&K) -> bool) -> Option<K> {
        let c = active.as_mut()?;
        if !valid(&c.target) {
            *active = None;
            return None;
        }
        c.elapsed = c.elapsed.saturating_add(1);
        if c.elapsed >= c.duration { active.take().map(|c| c.target) } else { None }
    }
}

/// True on each full interval of continuous activity. Zero disables the effect.
pub fn periodic(elapsed: u32, interval: u32) -> bool {
    interval != 0 && elapsed != 0 && elapsed.is_multiple_of(interval)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn interruption_on_the_last_tick_prevents_completion() {
        let mut c = Some(Channel::new(7, 2));
        assert_eq!(Channel::advance(&mut c, |_| true), None);
        assert_eq!(Channel::advance(&mut c, |_| false), None);
        assert!(c.is_none());
        assert!(!periodic(0, 4) && !periodic(1, 0) && periodic(8, 4));
    }
}
