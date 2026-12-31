use super::{WinCondition, fraction};

/// One goal evaluated against the game's current state. Include any
/// previously completed steps when deriving progress from consumed supplies.
pub trait Objective<State: ?Sized> {
    /// A stable name that distinguishes this goal from the others.
    type Id: Eq;

    /// Which objective this is.
    fn id(&self) -> Self::Id;

    /// Fraction complete from zero to one.
    fn progress(&self, state: &State) -> f32;

    /// Whether the prerequisites are met.
    fn available(&self, _state: &State) -> bool {
        true
    }

    /// Whether the goal has been reached, even if it is no longer available.
    fn complete(&self, state: &State) -> bool {
        fraction(self.progress(state)) == 1.
    }
}

/// IDs of unfinished goals whose prerequisites are met, in display order.
pub fn active_objectives<'a, S: ?Sized, O: Objective<S>>(
    goals: &'a [O],
    state: &'a S,
) -> impl Iterator<Item = O::Id> + 'a {
    goals.iter().filter(|goal| !goal.complete(state) && goal.available(state)).map(Objective::id)
}

/// Mean progress across all goals, including locked ones. No goals gives zero.
pub fn objective_progress<S: ?Sized, O: Objective<S>>(goals: &[O], state: &S) -> f32 {
    goals.iter().map(|goal| fraction(goal.progress(state))).sum::<f32>() / goals.len().max(1) as f32
}

/// Win when every goal in a nonempty list is complete. Locked goals still count.
pub struct AllObjectivesComplete<'a, O>(pub &'a [O]);

impl<S: ?Sized, O: Objective<S>> WinCondition<S> for AllObjectivesComplete<'_, O> {
    type Outcome = ();

    fn evaluate(&self, state: &S) -> Option<()> {
        (!self.0.is_empty() && self.0.iter().all(|goal| goal.complete(state))).then_some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Goal(usize);
    impl Objective<[f32]> for Goal {
        type Id = usize;
        fn id(&self) -> usize {
            self.0
        }
        fn progress(&self, state: &[f32]) -> f32 {
            state[self.0]
        }
        fn available(&self, state: &[f32]) -> bool {
            self.0 == 0 || state[0] >= 1.
        }
    }

    #[test]
    fn locked_goals_count_toward_the_total_and_empty_lists_never_win() {
        let goals = [Goal(0), Goal(2), Goal(1)];
        let win = AllObjectivesComplete(&goals);
        let state: &[f32] = &[0.75, -1., f32::NAN];
        assert_eq!(active_objectives(&goals, state).collect::<Vec<_>>(), [0]);
        assert_eq!(objective_progress(&goals, state), 0.25);
        assert_eq!(win.evaluate(state), None);
        let unlocked: &[f32] = &[2., 0., 0.5];
        assert_eq!(active_objectives(&goals, unlocked).collect::<Vec<_>>(), [2, 1]);
        assert_eq!(objective_progress(&goals, unlocked), 0.5);
        assert_eq!(win.evaluate(unlocked), None);
        assert_eq!(win.evaluate(&[1.; 3][..]), Some(()));
        assert_eq!(AllObjectivesComplete(&goals[..0]).evaluate(state), None);
        assert_eq!(objective_progress(&goals[..0], state), 0.);
    }
}
