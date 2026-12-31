use super::HasCharges;

/// A limited supply that recovers in fixed ticks. Store the timer with the
/// charges so rewinding a player also rewinds their recovery.
pub trait Regenerating: HasCharges {
    /// Ticks between gains. Zero disables recovery.
    fn regeneration_interval(&self) -> u32;
    /// Units gained per interval.
    fn regeneration_amount(&self) -> u32 {
        1
    }
    /// Time from spending or taking damage to the first gain. Zero allows
    /// a gain on the next tick.
    fn regeneration_delay(&self) -> u32 {
        self.regeneration_interval()
    }
    /// Ticks until the next gain, or zero when no timer is running.
    fn regeneration_remaining(&self) -> u32;
    /// Store the new timer.
    fn set_regeneration_remaining(&mut self, ticks: u32);

    /// Restart the delay, for example when an empty shield takes another hit.
    fn delay_regeneration(&mut self) {
        self.set_regeneration_remaining(self.regeneration_delay().max(1));
    }

    /// Spend in full and delay recovery only on a successful nonzero spend.
    fn spend_and_delay(&mut self, cost: u32) -> bool {
        if !self.try_consume(cost) {
            return false;
        }
        if cost != 0 {
            self.delay_regeneration();
        }
        true
    }
}

/// Advance recovery once and return the amount restored. A partially filled
/// supply with no timer starts a fresh interval. A full supply clears its timer.
pub fn regenerate<T: Regenerating>(supply: &mut T) -> u32 {
    let interval = supply.regeneration_interval();
    let left = supply.regeneration_remaining();
    if supply.is_full() || interval == 0 {
        if left != 0 {
            supply.set_regeneration_remaining(0);
        }
        return 0;
    }
    let ticks = if left == 0 { interval } else { left };
    if ticks > 1 {
        supply.set_regeneration_remaining(ticks - 1);
        return 0;
    }
    let gained = supply.replenish(supply.regeneration_amount());
    supply.set_regeneration_remaining(if supply.is_full() { 0 } else { interval });
    gained
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Battery {
        charge: u32,
        wait: u32,
        interval: u32,
    }
    impl HasCharges for Battery {
        fn charges(&self) -> u32 {
            self.charge
        }
        fn capacity(&self) -> u32 {
            5
        }
        fn set_charges(&mut self, n: u32) {
            self.charge = n;
        }
    }
    impl Regenerating for Battery {
        fn regeneration_interval(&self) -> u32 {
            self.interval
        }
        fn regeneration_amount(&self) -> u32 {
            2
        }
        fn regeneration_delay(&self) -> u32 {
            3
        }
        fn regeneration_remaining(&self) -> u32 {
            self.wait
        }
        fn set_regeneration_remaining(&mut self, n: u32) {
            self.wait = n;
        }
    }

    #[test]
    fn only_real_spends_delay_recovery_and_the_last_gain_fits() {
        let mut b = Battery { charge: 5, wait: 0, interval: 2 };
        assert!(b.spend_and_delay(5));
        assert_eq!((b.charge, b.wait), (0, 3));
        assert_eq!(regenerate(&mut b), 0);
        assert!(!b.spend_and_delay(1));
        assert!(b.spend_and_delay(0));
        assert_eq!(b.wait, 2);
        assert_eq!([(); 6].map(|_| regenerate(&mut b)), [0, 2, 0, 2, 0, 1]);
        assert_eq!((b.charge, b.wait), (5, 0));
    }

    #[test]
    fn disabling_and_reenabling_recovery_starts_a_new_interval() {
        let mut b = Battery { charge: 1, wait: 1, interval: 0 };
        assert_eq!(regenerate(&mut b), 0);
        assert_eq!((b.wait, b.charge), (0, 1));
        b.interval = 2;
        assert_eq!(regenerate(&mut b), 0);
        assert_eq!(regenerate(&mut b), 2);
        b.delay_regeneration();
        b.refill();
        assert_eq!(regenerate(&mut b), 0);
        assert_eq!(b.wait, 0);
    }
}
