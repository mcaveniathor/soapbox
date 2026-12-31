/// A condition with a game-defined failure, such as a missing item or a
/// reason for a disabled button. Check the same rules again before acting.
pub trait Requirement<State: ?Sized> {
    /// What to report when the condition fails.
    type Failure;

    /// Whether this state satisfies the condition.
    fn check(&self, state: &State) -> Result<(), Self::Failure>;
}

/// Report unmet conditions in priority order. Iteration checks only as
/// many rules as the caller requests.
pub fn unmet_requirements<'a, S: ?Sized, R: Requirement<S>>(
    rules: &'a [R],
    state: &'a S,
) -> impl Iterator<Item = R::Failure> + 'a {
    rules.iter().filter_map(|rule| rule.check(state).err())
}

/// The first reason an action is blocked, if any.
pub fn first_failure<S: ?Sized, R: Requirement<S>>(rules: &[R], state: &S) -> Option<R::Failure> {
    unmet_requirements(rules, state).next()
}

/// Whether every requirement passes. An empty list passes.
pub fn all_of<S: ?Sized, R: Requirement<S>>(rules: &[R], state: &S) -> bool {
    first_failure(rules, state).is_none()
}

/// Whether at least one requirement passes. An empty list fails.
pub fn any_of<S: ?Sized, R: Requirement<S>>(rules: &[R], state: &S) -> bool {
    rules.iter().any(|r| r.check(state).is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Minimum(u32);
    impl Requirement<u32> for Minimum {
        type Failure = u32;
        fn check(&self, n: &u32) -> Result<(), u32> {
            if *n >= self.0 { Ok(()) } else { Err(self.0 - *n) }
        }
    }

    #[test]
    fn failures_preserve_priority_and_counts_are_inclusive() {
        let rules = [Minimum(2), Minimum(8), Minimum(5)];
        assert_eq!(first_failure(&rules, &2), Some(6));
        assert_eq!(unmet_requirements(&rules, &2).collect::<Vec<_>>(), [6, 3]);
        assert!(any_of(&rules, &2));
        assert!(!all_of(&rules, &2));
        assert!(all_of(&rules, &8));
        assert!(!any_of(&rules, &1));
        assert!(all_of(&rules[..0], &0));
        assert!(!any_of(&rules[..0], &0));
    }
}
