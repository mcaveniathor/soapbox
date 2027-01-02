//! Simulation time and survival supplies.

/// Rules for a calendar with equal-length seasons. Days start at one.
#[derive(Clone, Copy, Debug)]
pub struct Calendar {
    /// Fixed steps in one day. Zero pauses time.
    pub ticks_per_day: u32,
    /// Days per season. Zero means one.
    pub days_per_season: u32,
    /// Seasons before the year repeats. Zero means one.
    pub seasons: u32,
}
impl Calendar {
    /// Advance one simulation step. Returns true on the first tick of a new day.
    /// For faster simulation, call once for every step to preserve scheduled events.
    pub fn tick(&self, day: &mut u32, elapsed: &mut u32) -> bool {
        if self.ticks_per_day == 0 || *day == u32::MAX {
            return false;
        }
        *elapsed = elapsed.saturating_add(1);
        if *elapsed < self.ticks_per_day {
            return false;
        }
        *elapsed = 0;
        *day += 1;
        true
    }
    /// One-based year, season and day within the season.
    pub fn date(&self, day: u32) -> (u32, u32, u32) {
        let n = day.saturating_sub(1);
        let len = self.days_per_season.max(1);
        let seasons = self.seasons.max(1);
        let season = n / len;
        (1 + season / seasons, 1 + season % seasons, 1 + n % len)
    }
    /// Check for an event every given number of days starting on the first date.
    pub fn scheduled(&self, day: u32, first: u32, interval: u32) -> bool {
        interval != 0 && day >= first && (day - first).is_multiple_of(interval)
    }
}

/// Amount of a survival supply such as air, food or water.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(any(feature = "multiplayer", feature = "save-games"), derive(serde::Serialize, serde::Deserialize))]
pub struct Need(pub u32);
impl Need {
    /// Consume, then recover up to capacity. True only on transition to empty.
    pub fn advance(&mut self, drain: u32, recover: u32, capacity: u32) -> bool {
        let before = self.0;
        self.0 = self.0.saturating_sub(drain).saturating_add(recover).min(capacity);
        before != 0 && self.0 == 0
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn calendar_rolls_over_and_schedules_by_absolute_day() {
        let c = Calendar { ticks_per_day: 2, days_per_season: 3, seasons: 4 };
        let (mut day, mut elapsed) = (12, 0);
        assert!(!c.tick(&mut day, &mut elapsed));
        assert!(c.tick(&mut day, &mut elapsed));
        assert_eq!(c.date(day), (2, 1, 1));
        assert!(c.scheduled(day, 1, 3));
    }
    #[test]
    fn depletion_fires_only_once_until_recharged() {
        let mut air = Need(2);
        assert!(air.advance(3, 0, 2));
        assert!(!air.advance(1, 0, 2));
        assert!(!air.advance(0, 5, 2));
        assert_eq!(air.0, 2);
    }
}
