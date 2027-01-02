/// An interruptible action in game-owned state. Store the action and time
/// left together. Keep delays between uses separate with [`super::HasCooldown`].
pub trait TimedAction {
    /// What to return on cancellation or completion, such as the pilot doing a repair.
    type Action;

    /// The current action and its remaining fixed ticks, or none when idle.
    fn action(&self) -> Option<(Self::Action, u32)>;

    /// Duration of a new action in ticks. Zero disallows starting it.
    /// Keep the duration stable while the action runs.
    fn action_duration(&self, action: &Self::Action) -> u32;

    /// Store the action and remaining ticks, or clear both when idle.
    fn set_action(&mut self, action: Option<(Self::Action, u32)>);
}

/// Start an allowed action on an idle actor. Repeated presses never reset progress.
pub fn start_action<T: TimedAction>(state: &mut T, action: T::Action) -> bool {
    if state.action().is_some() {
        return false;
    }
    let ticks = state.action_duration(&action);
    if ticks == 0 {
        return false;
    }
    state.set_action(Some((action, ticks)));
    true
}

/// Interrupt the current action without completing it.
pub fn cancel_action<T: TimedAction>(state: &mut T) -> Option<T::Action> {
    let (action, _) = state.action()?;
    state.set_action(None);
    Some(action)
}

/// Advance one fixed tick. Return the completed action exactly once and
/// clear it before the caller applies the result. Check interruptions first.
pub fn tick_action<T: TimedAction>(state: &mut T) -> Option<T::Action> {
    super::contribute(state, [1])
}

/// Fraction of the current action elapsed. Idle actors return zero.
/// Use the return value of [`tick_action`] to detect completion.
pub fn action_progress<T: TimedAction>(state: &T) -> f32 {
    let Some((action, left)) = state.action() else {
        return 0.;
    };
    let total = state.action_duration(&action);
    super::count_fraction(total.saturating_sub(left), total)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Work(Option<(u32, u32)>);
    impl TimedAction for Work {
        type Action = u32;

        fn action(&self) -> Option<(u32, u32)> {
            self.0
        }
        fn action_duration(&self, action: &u32) -> u32 {
            *action
        }
        fn set_action(&mut self, action: Option<(u32, u32)>) {
            self.0 = action;
        }
    }

    #[test]
    fn several_contributors_can_finish_one_action_only_once() {
        use crate::gameplay::contribute;
        let mut work = Work(Some((5, 5)));
        assert_eq!(contribute(&mut work, []), None);
        assert_eq!(contribute(&mut work, [1, 2]), None);
        assert_eq!(work.action(), Some((5, 2)));
        assert_eq!(contribute(&mut work, [u32::MAX, 1]), Some(5));
        assert_eq!(contribute(&mut work, [1]), None);
    }

    #[test]
    fn the_last_tick_of_a_long_action_is_still_work() {
        let mut work = Work(Some((u32::MAX, 1)));
        assert!(action_progress(&work) < 1.);
        assert_eq!(tick_action(&mut work), Some(u32::MAX));
    }

    #[test]
    fn actions_finish_once_or_cancel_without_a_result() {
        let mut work = Work::default();
        assert!(!start_action(&mut work, 0));
        assert_eq!(work.action(), None);
        assert!(start_action(&mut work, 4));
        assert_eq!(action_progress(&work), 0.);
        assert_eq!(tick_action(&mut work), None);
        assert!(!start_action(&mut work, 2));
        assert_eq!(action_progress(&work), 0.25);
        assert_eq!(cancel_action(&mut work), Some(4));
        assert_eq!(cancel_action(&mut work), None);
        assert_eq!(tick_action(&mut work), None);
        assert_eq!(action_progress(&work), 0.);
        assert!(start_action(&mut work, 2));
        assert_eq!(tick_action(&mut work), None);
        assert_eq!(tick_action(&mut work), Some(2));
        assert_eq!(tick_action(&mut work), None);
        assert!(start_action(&mut work, 1));
        assert_eq!(tick_action(&mut work), Some(1));
    }
}
