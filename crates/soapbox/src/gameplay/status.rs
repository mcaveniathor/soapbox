use super::HasLifetime;

/// What happens when another effect of the same kind arrives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "abilities", derive(serde::Serialize, serde::Deserialize))]
pub enum Stacking {
    /// Replace all existing copies with the new effect.
    Replace,
    /// Keep the original effect but reset its timer to the incoming duration.
    Refresh,
    /// Add the incoming duration to the original timer, saturating at the tick limit.
    Extend,
    /// Keep independent timers up to the limit. Ignore further applications.
    Stack {
        /// Maximum active copies of this kind. Zero disables it.
        maximum: usize,
    },
    /// Keep the original effect until it expires.
    Ignore,
}

/// A temporary modifier. Use the same stacking rule for every effect of a
/// kind. The game decides how active effects change movement, damage or stats.
pub trait StatusEffect: HasLifetime {
    /// What identifies effects that interact with one another.
    type Kind: Eq;

    /// The kind of effect to check for existing copies.
    fn kind(&self) -> Self::Kind;

    /// How repeated applications combine.
    fn stacking(&self) -> Stacking;
}

/// Apply a nonexpired effect and report whether the application was accepted.
/// Store the vector in the same simulation state as the affected character.
pub fn apply_effect<E: StatusEffect>(active: &mut Vec<E>, incoming: E) -> bool {
    if incoming.expired() {
        return false;
    }
    active.retain(|effect| !effect.expired());
    let kind = incoming.kind();
    let policy = incoming.stacking();
    match policy {
        Stacking::Replace => active.retain(|effect| effect.kind() != kind),
        Stacking::Stack { maximum } => {
            if active.iter().filter(|effect| effect.kind() == kind).count() >= maximum {
                return false;
            }
        }
        Stacking::Refresh | Stacking::Extend | Stacking::Ignore => {
            if let Some(old) = active.iter_mut().find(|effect| effect.kind() == kind) {
                let ticks = match policy {
                    Stacking::Refresh => incoming.ticks_left(),
                    Stacking::Extend => old.ticks_left().saturating_add(incoming.ticks_left()),
                    _ => return false,
                };
                old.set_ticks_left(ticks);
                return true;
            }
        }
    }
    active.push(incoming);
    true
}

/// Advance effects one fixed tick and remove those that ran out. Call after
/// applying their benefits so a one-tick effect lasts for one tick.
pub fn tick_effects<E: StatusEffect>(active: &mut Vec<E>) {
    active.retain_mut(|effect| {
        effect.set_ticks_left(effect.ticks_left().saturating_sub(1));
        !effect.expired()
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use Stacking::*;

    #[derive(Clone, Copy, Debug, PartialEq)]
    struct Buff(char, u32, u8, Stacking);
    impl HasLifetime for Buff {
        fn ticks_left(&self) -> u32 {
            self.1
        }
        fn set_ticks_left(&mut self, ticks: u32) {
            self.1 = ticks;
        }
    }
    impl StatusEffect for Buff {
        type Kind = char;
        fn kind(&self) -> char {
            self.0
        }
        fn stacking(&self) -> Stacking {
            self.3
        }
    }

    #[test]
    fn only_replacement_changes_strength_and_extension_saturates() {
        for (policy, duration, strength) in [(Replace, 3, 9), (Refresh, 3, 2), (Extend, 8, 2), (Ignore, 5, 2)] {
            let other = Buff('b', 4, 2, policy);
            let mut active = vec![other, Buff('a', 5, 2, policy)];
            assert_eq!(apply_effect(&mut active, Buff('a', 3, 9, policy)), policy != Ignore);
            assert_eq!(active, [other, Buff('a', duration, strength, policy)]);
        }
        let mut active = vec![Buff('a', u32::MAX, 1, Extend)];
        assert!(apply_effect(&mut active, Buff('a', 1, 1, Extend)));
        assert_eq!(active[0].ticks_left(), u32::MAX);
    }

    #[test]
    fn each_stack_expires_independently_and_frees_its_place() {
        let mut active = Vec::new();
        let effect = |n| Buff('a', n, 2, Stack { maximum: 2 });
        assert!(!apply_effect(&mut active, Buff('a', 1, 2, Stack { maximum: 0 })));
        assert!(!apply_effect(&mut active, effect(0)));
        assert!(apply_effect(&mut active, effect(1)));
        assert!(apply_effect(&mut active, effect(3)));
        assert!(!apply_effect(&mut active, effect(4)));
        tick_effects(&mut active);
        assert_eq!(active, [effect(2)]);
        assert!(apply_effect(&mut active, effect(4)));
        assert_eq!(active, [effect(2), effect(4)]);
    }
}
