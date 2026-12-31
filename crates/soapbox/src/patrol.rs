//! Patrols for guards, couriers and other agents. The game supplies movement
//! between stops. Interrupt a route to investigate and resume the same leg.
//!
//! ```
//! use soapbox::prelude::*;
//!
//! let mut route = Patrol::new(["gate", "dock"], PatrolMode::Loop, 0).unwrap();
//! assert_eq!(route.tick("gate"), Some("dock"));
//! route.investigate("shed", 1);
//! assert_eq!(route.tick("gate"), Some("shed"));
//! assert_eq!(route.tick("shed"), None);
//! assert_eq!(route.tick("shed"), Some("dock"));
//! ```

/// What to do after the last stop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PatrolMode {
    /// Continue from the first stop.
    Loop,
    /// Retrace the route, turning at each end.
    PingPong,
}

/// A repeating route through game-defined nodes, such as room IDs or grid
/// coordinates. Store this on the copy that decides where the agent goes.
#[derive(Debug, Clone)]
pub struct Patrol<N> {
    stops: Vec<N>,
    mode: PatrolMode,
    index: usize,
    reverse: bool,
    wait: u32,
    remaining: u32,
    detour: Option<(N, u32)>,
}

impl<N: Copy + PartialEq> Patrol<N> {
    /// Start toward the first stop and wait `wait` fixed ticks at each stop.
    /// A single stop holds a post. An empty route returns `None`.
    pub fn new(stops: impl IntoIterator<Item = N>, mode: PatrolMode, wait: u32) -> Option<Self> {
        let stops: Vec<_> = stops.into_iter().collect();
        if stops.is_empty() {
            return None;
        }
        Some(Self { stops, mode, index: 0, reverse: false, wait, remaining: wait, detour: None })
    }

    /// Replace the current detour. Time spent traveling does not count toward
    /// the search. The previous patrol and its remaining wait are preserved.
    pub fn investigate(&mut self, node: N, search_ticks: u32) {
        self.detour = Some((node, search_ticks));
    }

    /// Current investigation target, including during a search at that node.
    pub fn investigation(&self) -> Option<N> {
        self.detour.map(|(node, _)| node)
    }

    /// Resume the patrol now, for example when a door blocks a detour.
    pub fn resume(&mut self) {
        self.detour = None;
    }

    /// Advance one fixed tick at `here`. Return the destination to move
    /// toward, or `None` to stand still. For continuous movement call this
    /// at nodes only, leaving the agent to finish its current step in between.
    pub fn tick(&mut self, here: N) -> Option<N> {
        if let Some((node, left)) = &mut self.detour {
            if *node != here {
                return Some(*node);
            }
            if *left > 0 {
                *left -= 1;
                return None;
            }
            self.resume();
        }
        if self.stops[self.index] != here {
            return Some(self.stops[self.index]);
        }
        if self.remaining > 0 {
            self.remaining -= 1;
            return None;
        }
        self.remaining = self.wait;
        if self.stops.len() == 1 {
            return None;
        }
        match self.mode {
            PatrolMode::Loop => self.index = (self.index + 1) % self.stops.len(),
            PatrolMode::PingPong => {
                if self.index == 0 {
                    self.reverse = false;
                }
                if self.index == self.stops.len() - 1 {
                    self.reverse = true;
                }
                if self.reverse {
                    self.index -= 1;
                } else {
                    self.index += 1;
                }
            }
        }
        let next = self.stops[self.index];
        (next != here).then_some(next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn routes_wrap_or_retrace_without_repeating_endpoints() {
        for (mode, expected) in [(PatrolMode::Loop, [0, 1, 2, 0, 1, 2]), (PatrolMode::PingPong, [0, 1, 2, 1, 0, 1])] {
            let mut route = Patrol::new(0..3, mode, 0).unwrap();
            let mut at = 9;
            for next in expected {
                assert_eq!(route.tick(at), Some(next));
                at = next;
            }
        }
        assert!(Patrol::<u8>::new([], PatrolMode::Loop, 0).is_none());
        let mut post = Patrol::new([3], PatrolMode::PingPong, 0).unwrap();
        assert_eq!(post.tick(1), Some(3));
        assert_eq!(post.tick(3), None);
    }

    #[test]
    fn detours_on_the_return_leg_keep_the_direction_and_exact_remaining_wait() {
        let mut route = Patrol::new(0..4, PatrolMode::PingPong, 3).unwrap();
        for (here, next) in [(0, 1), (1, 2), (2, 3), (3, 2)] {
            assert_eq!(std::array::from_fn(|_| route.tick(here)), [None; 3]);
            assert_eq!(route.tick(here), Some(next));
        }
        assert_eq!(route.tick(2), None);
        route.investigate(9, 1);
        assert_eq!(route.tick(2), Some(9));
        assert_eq!(route.tick(9), None);
        assert_eq!(route.tick(9), Some(2));
        route.investigate(2, 0);
        assert_eq!(route.tick(2), None);
        assert_eq!(route.investigation(), None);
        assert_eq!(route.tick(2), None);
        assert_eq!(route.tick(2), Some(1));
    }

    #[test]
    fn a_detour_waits_on_arrival_and_preserves_the_unfinished_patrol_pause() {
        let mut p = Patrol::new([0, 1], PatrolMode::Loop, 2).unwrap();
        assert_eq!(p.tick(0), None);
        p.investigate(2, 10);
        p.investigate(3, 2);
        assert_eq!(p.tick(0), Some(3));
        assert_eq!(p.tick(2), Some(3));
        assert_eq!(p.tick(3), None);
        assert_eq!(p.tick(3), None);
        assert_eq!(p.investigation(), Some(3));
        assert_eq!(p.tick(3), Some(0));
        assert_eq!(p.investigation(), None);
        assert_eq!(p.tick(0), None);
        assert_eq!(p.tick(0), Some(1));
        p.investigate(4, 0);
        p.resume();
        assert_eq!(p.tick(0), Some(1));
    }
}
