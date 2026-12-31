//! Choose what a player can do within reach. Use the same function to draw a
//! prompt and to resolve a button press. In an online game, repeat the search
//! on the host with the sender's current position and permissions.
//!
//! ```
//! use soapbox::prelude::*;
//!
//! let mut nearby = Interactions::new(Vec2::ZERO, 3.0);
//! nearby.blocked(Vec2::X, 1, "Needs a key");
//! nearby.offer(Vec2::Y * 2.0, 2, "lever", "Pull lever");
//! let choice = nearby.finish().unwrap();
//! assert_eq!(choice.prompt(), "Pull lever");
//! assert_eq!(choice.into_action(), Some("lever"));
//! ```
//!
//! Use a separate search for each control. Skip hidden targets altogether.
//! With `controls`, put an `InteractionHint` on UI text for a rebindable prompt.

use std::borrow::Cow;

use bevy::math::NormedVectorSpace;

/// Someone who can use things nearby, in two or three dimensions.
pub trait Interactor {
    /// A position in game coordinates, such as `Vec2` or `Vec3`.
    type Position: NormedVectorSpace<Scalar = f32>;

    /// Where to measure distances from.
    fn interaction_origin(&self) -> Self::Position;

    /// The greatest distance at which this actor can interact.
    fn reach(&self) -> f32;
}

/// Something an actor can use. A target can borrow other game state, such
/// as a lock and the actor's inventory. Repeat the check before acting.
pub trait Interactable<A: Interactor> {
    /// The game action chosen when the player presses the button.
    type Action;

    /// Offer an action, explain why it's blocked, or return `None` to hide it.
    fn interaction(&self, actor: &A) -> Option<InteractionChoice<Self::Action>>;
}

/// Whether a single target is in range, with the same limits as [`Interactions::for_actor`].
pub fn within_reach<I: Interactor>(actor: &I, target: I::Position) -> bool {
    in_range(actor.interaction_origin().distance(target), actor.reach())
}

fn in_range(distance: f32, reach: f32) -> bool {
    reach.is_finite() && distance.is_finite() && distance <= reach
}

/// The closest usable action, or an explanation when nothing nearby is usable.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InteractionChoice<A> {
    action: Option<A>,
    prompt: Cow<'static, str>,
}

impl<A> InteractionChoice<A> {
    /// Offer an action with a prompt for the player.
    pub fn available(action: A, prompt: impl Into<Cow<'static, str>>) -> Self {
        Self { action: Some(action), prompt: prompt.into() }
    }

    /// Explain why an action isn't available.
    pub fn blocked(reason: impl Into<Cow<'static, str>>) -> Self {
        Self { action: None, prompt: reason.into() }
    }

    /// The action label or the reason the player can't act.
    pub fn prompt(&self) -> &str {
        &self.prompt
    }

    /// Inspect the action, for example to highlight its target.
    pub fn action(&self) -> Option<&A> {
        self.action.as_ref()
    }

    /// Take the game action. A blocked choice never supplies one.
    pub fn into_action(self) -> Option<A> {
        self.action
    }
}

/// A search for one player and one button, using game positions such as
/// `Vec2` or `Vec3`. Lower keys win equal distances. Use a unique, stable
/// key such as a player slot so different copies agree even if their query
/// orders differ. Equal keys at equal distances keep the first offer.
pub struct Interactions<V, K, A> {
    origin: V,
    reach: f32,
    best: Option<(f32, K, InteractionChoice<A>)>,
}

impl<V: NormedVectorSpace<Scalar = f32>, K: Ord, A> Interactions<V, K, A> {
    /// Search up to and including `reach`. Negative or nonfinite reach
    /// disables the search. Nonfinite distances never qualify.
    pub fn new(origin: V, reach: f32) -> Self {
        Self { origin, reach, best: None }
    }

    /// Start a search at the actor's current position and reach.
    pub fn for_actor(actor: &impl Interactor<Position = V>) -> Self {
        Self::new(actor.interaction_origin(), actor.reach())
    }

    /// Consider a target the player can use now.
    pub fn offer(&mut self, at: V, key: K, action: A, prompt: impl Into<Cow<'static, str>>) {
        self.consider(at, key, || Some(InteractionChoice::available(action, prompt)));
    }

    /// Explain an unavailable target. Any usable target in reach takes precedence.
    pub fn blocked(&mut self, at: V, key: K, reason: impl Into<Cow<'static, str>>) {
        self.consider(at, key, || Some(InteractionChoice::blocked(reason)));
    }

    /// Ask an in-range target what it offers the actor used to start this search.
    pub fn target<I: Interactor<Position = V>>(
        &mut self,
        at: V,
        key: K,
        actor: &I,
        target: &impl Interactable<I, Action = A>,
    ) {
        self.consider(at, key, || target.interaction(actor));
    }

    fn consider(&mut self, at: V, key: K, choice: impl FnOnce() -> Option<InteractionChoice<A>>) {
        let distance = self.origin.distance(at);
        if !in_range(distance, self.reach) {
            return;
        }
        let Some(choice) = choice() else { return };
        if let Some((d, k, best)) = &self.best
            && (choice.action.is_none(), distance, &key) >= (best.action.is_none(), *d, k)
        {
            return;
        }
        self.best = Some((distance, key, choice));
    }

    /// Return the best offer, or `None` if no target was within reach.
    pub fn finish(self) -> Option<InteractionChoice<A>> {
        self.best.map(|(_, _, choice)| choice)
    }
}

#[cfg(feature = "controls")]
use bevy::prelude::*;

/// A UI label that follows the player's key or gamepad binding. Call
/// [`show`](Self::show) each update, including when the target disappears.
/// The game supplies the text style and layout.
#[cfg(feature = "controls")]
#[derive(Component, Clone, PartialEq, Eq)]
#[require(Text)]
pub struct InteractionHint {
    control: &'static str,
    choice: Option<(bool, Cow<'static, str>)>,
}

#[cfg(feature = "controls")]
impl InteractionHint {
    /// Start with an empty label for a named control.
    pub fn new(control: &'static str) -> Self {
        Self { control, choice: None }
    }

    /// Display the binding and action, just the blocked reason, or nothing.
    pub fn show<A>(&mut self, choice: Option<&InteractionChoice<A>>) {
        self.choice = choice.map(|c| (c.action.is_some(), c.prompt.clone()));
    }
}

#[cfg(feature = "controls")]
pub(crate) fn plugin(app: &mut App) {
    app.add_systems(PostUpdate, update_hints);
}

#[cfg(feature = "controls")]
fn update_hints(keys: crate::client::KeyNames, mut hints: Query<(&InteractionHint, &mut Text)>) {
    for (hint, mut text) in &mut hints {
        let value = match &hint.choice {
            Some((true, prompt)) => format!("[{}]  {prompt}", keys.name(hint.control)),
            Some((false, reason)) => reason.to_string(),
            None => String::new(),
        };
        text.set_if_neq(Text(value));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::math::{Vec2, Vec3};

    #[test]
    fn usable_targets_win_then_distance_then_stable_key() {
        for keys in [[2, 1], [1, 2]] {
            let mut search = Interactions::new(Vec2::ZERO, 5.);
            search.offer(Vec2::X * 4., 0, 0, "Far");
            for key in keys {
                search.offer(Vec2::Y * 2., key, key, "Near");
            }
            search.blocked(Vec2::X, 3, "Locked");
            let best = search.finish().unwrap();
            assert_eq!(best.action(), Some(&1));
            assert_eq!(best.prompt(), "Near");
        }
    }

    #[test]
    fn a_blocked_target_explains_the_problem_without_granting_an_action() {
        let mut search = Interactions::new(Vec3::ZERO, 2.);
        search.blocked(Vec3::Y * 2., 1, "No power");
        search.blocked(Vec3::Z, 2, "Full");
        search.offer(Vec3::Z * 2.01, 0, (), "Open");
        let best = search.finish().unwrap();
        assert_eq!(best.prompt(), "Full");
        assert_eq!(best.into_action(), None);
    }

    struct Arm(f32);

    impl Interactor for Arm {
        type Position = Vec3;

        fn interaction_origin(&self) -> Vec3 {
            Vec3::X
        }

        fn reach(&self) -> f32 {
            self.0
        }
    }

    #[test]
    fn targets_can_hide_explain_or_offer_an_action_within_reach() {
        struct Door(u8);
        impl Interactable<Arm> for Door {
            type Action = u8;

            fn interaction(&self, actor: &Arm) -> Option<InteractionChoice<u8>> {
                match self.0 {
                    0 => None,
                    1 => Some(InteractionChoice::blocked("Locked")),
                    2 if actor.reach() == 2. => Some(InteractionChoice::available(2, "Open")),
                    _ => panic!("unexpected target or actor"),
                }
            }
        }
        let actor = Arm(2.);
        let search = || {
            let mut nearby = Interactions::for_actor(&actor);
            nearby.target(Vec3::X, 0, &actor, &Door(0));
            nearby.target(Vec3::X * 4., 3, &actor, &Door(3));
            nearby.target(Vec3::X, 1, &actor, &Door(1));
            nearby
        };
        assert_eq!(search().finish(), Some(InteractionChoice::blocked("Locked")));
        let mut nearby = search();
        nearby.target(Vec3::X * 3., 2, &actor, &Door(2));
        assert_eq!(nearby.finish(), Some(InteractionChoice::available(2, "Open")));
    }

    #[test]
    fn reach_includes_the_boundary_and_rejects_invalid_distances() {
        let target = Vec3::new(1., 3., 4.);
        let invalid = Vec3::splat(f32::NAN);
        for reach in [f32::NAN, f32::INFINITY, -1., 4.99, 5., 5.01] {
            let arm = Arm(reach);
            let expected = reach == 5. || reach == 5.01;
            assert_eq!(within_reach(&arm, target), expected);
            assert!(!within_reach(&arm, invalid));
            let mut search = Interactions::for_actor(&arm);
            search.offer(invalid, 0, false, "Invalid");
            search.offer(target, 1, true, "Valid");
            assert_eq!(search.finish().and_then(InteractionChoice::into_action), expected.then_some(true));
        }
        assert!(within_reach(&Arm(0.), Vec3::X));
    }
}
