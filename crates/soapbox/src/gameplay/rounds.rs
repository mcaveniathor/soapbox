/// Shared round state, measured in fixed ticks. Start at [`Self::Playing`]
/// for games that already wait for players in a lobby.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "multiplayer", derive(serde::Serialize, serde::Deserialize))]
pub enum RoundPhase {
    /// Waiting for the required players.
    #[default]
    Waiting,
    /// Ticks until play starts.
    Countdown(u32),
    /// The round accepts play.
    Playing,
    /// Ticks until the round can end. At zero the game may await confirmation.
    Celebrating(u32),
    /// The caller has received the end decision.
    Finished,
}

/// Game-specific conditions for starting and ending a round. A borrowed
/// view can read a scoreboard, host input or mission state each tick.
pub trait RoundRules {
    /// What the game should do next, such as restart or return to its lobby.
    type Next;
    /// Whether the countdown can start or continue.
    fn ready(&self) -> bool {
        true
    }
    /// Ticks of preparation before play.
    fn countdown_ticks(&self) -> u32 {
        0
    }
    /// Whether play has ended, for example according to a win condition.
    fn finished(&self) -> bool;
    /// Ticks to show the result before allowing the next step.
    fn celebration_ticks(&self) -> u32 {
        0
    }
    /// Return the next step, or wait at zero for a host decision.
    fn after_round(&self) -> Option<Self::Next>;
}

/// Advance one fixed tick. Losing readiness during countdown returns to
/// waiting. A new timer starts at its full duration. Zero skips the delay.
/// The end decision is returned once. Reset the phase to start another round.
pub fn advance_round<R: RoundRules>(phase: &mut RoundPhase, rules: &R) -> Option<R::Next> {
    use RoundPhase::*;
    *phase = match *phase {
        Waiting | Countdown(_) if !rules.ready() => Waiting,
        Waiting => match rules.countdown_ticks() {
            0 => Playing,
            ticks => Countdown(ticks),
        },
        Countdown(0 | 1) => Playing,
        Countdown(ticks) => Countdown(ticks - 1),
        Playing if rules.finished() => Celebrating(rules.celebration_ticks()),
        Celebrating(ticks) => Celebrating(ticks.saturating_sub(1)),
        other => other,
    };
    if *phase != Celebrating(0) {
        return None;
    }
    let next = rules.after_round()?;
    *phase = Finished;
    Some(next)
}

#[cfg(test)]
mod tests {
    use super::*;
    use RoundPhase::*;

    #[derive(Default)]
    struct Rules {
        ready: bool,
        won: bool,
        confirmed: bool,
        delay: u32,
    }

    impl RoundRules for Rules {
        type Next = u8;
        fn ready(&self) -> bool {
            self.ready
        }
        fn finished(&self) -> bool {
            self.won
        }
        fn countdown_ticks(&self) -> u32 {
            self.delay
        }
        fn celebration_ticks(&self) -> u32 {
            self.delay
        }
        fn after_round(&self) -> Option<u8> {
            self.confirmed.then_some(42)
        }
    }

    #[test]
    fn losing_readiness_restarts_countdown_and_the_end_decision_only_arrives_once() {
        let mut rules = Rules { delay: 2, ..Default::default() };
        let mut phase = Waiting;
        let mut step = |rules: &Rules, expected| {
            let next = advance_round(&mut phase, rules);
            assert_eq!(phase, expected);
            assert_eq!(next, (expected == Finished).then_some(42));
        };
        step(&rules, Waiting);
        rules.ready = true;
        step(&rules, Countdown(2));
        rules.ready = false;
        step(&rules, Waiting);
        rules.ready = true;
        step(&rules, Countdown(2));
        step(&rules, Countdown(1));
        step(&rules, Playing);
        step(&rules, Playing);
        rules.won = true;
        step(&rules, Celebrating(2));
        step(&rules, Celebrating(1));
        step(&rules, Celebrating(0));
        rules.confirmed = true;
        step(&rules, Finished);
        assert_eq!(advance_round(&mut phase, &rules), None);
        assert_eq!(phase, Finished);
        rules.delay = 0;
        phase = Waiting;
        assert_eq!(advance_round(&mut phase, &rules), None);
        assert_eq!(phase, Playing);
        assert_eq!(advance_round(&mut phase, &rules), Some(42));
        assert_eq!(phase, Finished);
    }
}
