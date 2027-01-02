//! Reusable rules for players, targets and matches. Implement traits on the
//! types that hold your data. The rules work without a window or a server.
//!
//! ```
//! use soapbox::prelude::*;
//!
//! #[derive(Component)]
//! struct Racer { slot: usize }
//! impl PlayerOwned for Racer {
//!     fn player_slot(&self) -> usize { self.slot }
//! }
//!
//! #[derive(Component)]
//! struct Laps(u16);
//! impl Scored for Laps {
//!     type Score = u16;
//!     fn score(&self) -> u16 { self.0 }
//! }
//!
//! fn places(racers: Query<(&Racer, &Laps)>) {
//!     for (slot, laps) in standings(racers) {
//!         println!("Player {slot} completed {laps} laps");
//!     }
//! }
//!
//! let finish = [(&Racer { slot: 1 }, &Laps(3)), (&Racer { slot: 2 }, &Laps(4))];
//! assert_eq!(standings(finish), [(2, 4), (1, 3)]);
//! assert!(winning_player(&FirstToScore(5), finish).is_none());
//! assert_eq!(winning_player(&FirstToScore(4), finish).unwrap().slot, 2);
//! ```

use std::iter::Sum;

use bevy::ecs::{component::Mutable, query::QueryFilter};
use bevy::prelude::{Commands, Component, Entity, Query};

mod actions;
mod campaign;
mod channel;
mod encounters;
mod equipment;
mod intercept;
mod loot;
mod macros;
mod objectives;
mod pickups;
mod regeneration;
mod requirements;
mod rounds;
mod spatial;
mod spawns;
mod stats;
mod status;
mod steering;
mod time;
mod work;
mod zones;

pub use actions::{TimedAction, action_progress, cancel_action, start_action, tick_action};
pub use campaign::{Decision, Experience, Quest, Relation, Reputation, Threat};
pub use channel::{Channel, periodic};
pub use encounters::{CapturePoint, Encounter, Exposure, Extraction};
pub use equipment::{Equipment, Equippable};
pub use intercept::{MovingTarget, intercept_direction, intercept_time, predicted_position};
pub use loot::{LootEntry, LootTable, roll_loot};
pub use objectives::{AllObjectivesComplete, Objective, active_objectives, objective_progress};
pub use pickups::{PickupMode, PickupRule, can_pick_up, pickup_winner};
pub use regeneration::{Regenerating, regenerate};
pub use requirements::{Requirement, all_of, any_of, first_failure, unmet_requirements};
pub use rounds::{RoundPhase, RoundRules, advance_round};
pub use spatial::{
    MovementInput, Targetable, lowest_health_ally, nearest_enemy, nearest_target, nearest_visible, targets_in_range,
};
pub use spawns::{SpawnPoint, nearest_spawn, random_spawn, safest_spawn, team_spawn};
pub use stats::{Modifier, StatModifier, modified_stat};
pub use status::{Stacking, StatusEffect, apply_effect, tick_effects};
pub use steering::{SteeringAgent, arrive, evade, flee, orbit, pursue, seek, steer_towards};
pub use time::{Calendar, Need};
pub use work::{ProductionQueue, WorkOrder, contribute};
pub use zones::{TriggerZone, ZoneEvent, ZoneOccupants};

#[cfg(feature = "multiplayer")]
use crate::multiplayer::Player;

/// Something that belongs to one player in this match.
///
/// A slot can be reused after a player leaves. Use the player's account
/// instead for records that outlive the connection.
pub trait PlayerOwned {
    /// The owner's slot in this match.
    fn player_slot(&self) -> usize;

    /// Whether this belongs to the given player.
    #[cfg(feature = "multiplayer")]
    fn belongs_to(&self, player: &Player) -> bool {
        self.player_slot() == player.slot
    }
}

/// What counts towards a player's place. Higher scores come first.
pub trait Scored {
    /// Use [`std::cmp::Reverse`] for a race where the lowest time wins.
    type Score: Ord;

    /// The current score.
    fn score(&self) -> Self::Score;
}

/// Players and their scores, best first. Lower slots come first in a tie.
/// Supply one entry per player. Keep the player reference for names or colours.
pub fn scoreboard<'a, P: PlayerOwned + 'a, S: Scored + 'a>(
    entries: impl IntoIterator<Item = (&'a P, &'a S)>,
) -> Vec<(&'a P, S::Score)> {
    let mut rows: Vec<_> = entries.into_iter().map(|(player, score)| (player, score.score())).collect();
    rows.sort_by(|(a, left), (b, right)| right.cmp(left).then_with(|| a.player_slot().cmp(&b.player_slot())));
    rows
}

/// The same order as [`scoreboard`], with just slots and scores for match results.
pub fn standings<'a, P: PlayerOwned + 'a, S: Scored + 'a>(
    entries: impl IntoIterator<Item = (&'a P, &'a S)>,
) -> Vec<(usize, S::Score)> {
    scoreboard(entries).into_iter().map(|(player, score)| (player.player_slot(), score)).collect()
}

/// A rule for deciding when play ends. The game chooses the state to inspect,
/// such as a player's score, a shared objective or the whole match.
pub trait WinCondition<State: ?Sized> {
    /// The result, which can include a draw or a defeat.
    type Outcome;

    /// Return `None` while play continues. Evaluate without changing the game
    /// so the same rule can drive a preview and the final decision.
    fn evaluate(&self, state: &State) -> Option<Self::Outcome>;
}

/// Qualify as soon as a score reaches or passes the goal.
#[derive(Clone, Copy, Debug)]
pub struct FirstToScore<S>(pub S);

impl<T: Scored> WinCondition<T> for FirstToScore<T::Score> {
    type Outcome = T::Score;

    fn evaluate(&self, state: &T) -> Option<Self::Outcome> {
        let score = state.score();
        (score >= self.0).then_some(score)
    }
}

/// Pick the highest qualifying outcome this tick, breaking ties by lower
/// player slot as in [`scoreboard`]. Supply one row per player.
pub fn winning_player<'a, P: PlayerOwned + 'a, S: 'a, C: WinCondition<S>>(
    condition: &C,
    entries: impl IntoIterator<Item = (&'a P, &'a S)>,
) -> Option<&'a P>
where
    C::Outcome: Ord,
{
    entries
        .into_iter()
        .filter_map(|(player, state)| Some((player, condition.evaluate(state)?)))
        .max_by(|(a, left), (b, right)| left.cmp(right).then_with(|| b.player_slot().cmp(&a.player_slot())))
        .map(|(player, _)| player)
}

/// A member of one team. In a free-for-all each player has their own team.
pub trait TeamMember {
    /// What identifies a team in this game.
    type Team: Eq;

    /// The team this member plays for.
    fn team(&self) -> Self::Team;

    /// Whether both members play for the same team.
    fn allied_with(&self, other: &Self) -> bool {
        self.team() == other.team()
    }
}

/// Whether the friendly fire rule permits a hit, including a hit on oneself.
pub fn can_damage<T: TeamMember>(attacker: &T, target: &T, friendly_fire: bool) -> bool {
    friendly_fire || !attacker.allied_with(target)
}

/// Add up the scores of the members of one team.
pub fn team_score<'a, T: TeamMember + 'a, S: Scored + 'a>(
    team: T::Team,
    entries: impl IntoIterator<Item = (&'a T, &'a S)>,
) -> S::Score
where
    S::Score: Sum,
{
    entries.into_iter().filter(|(member, _)| member.team() == team).map(|(_, score)| score.score()).sum()
}

/// How much health remains. The game decides how to apply damage and healing.
pub trait HasHealth {
    /// From zero (dead) to one (full).
    fn health_fraction(&self) -> f32;

    /// Whether no health remains.
    fn is_dead(&self) -> bool {
        self.health_fraction() <= 0.0
    }

    /// Whether health is below full, including zero.
    fn is_injured(&self) -> bool {
        self.health_fraction() < 1.0
    }
}

/// A target that decides how a hit affects its health, including armor or shields.
pub trait Damageable: HasHealth {
    /// What a hit carries, such as a number of points or a typed attack.
    type Damage;

    /// Apply the hit. Return any excess beyond a killing blow, or `None`
    /// if there is none or the game doesn't track it.
    fn apply_damage(&mut self, hit: Self::Damage) -> Option<Self::Damage>;
}

/// The result of a single hit, before the game awards points or respawns anyone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DamageOutcome<D> {
    /// True only on the transition from alive to dead.
    pub killed: bool,
    /// Excess damage reported by the target.
    pub overkill: Option<D>,
}

/// Apply one hit to a living target. An already dead target is left alone.
pub fn damage<T: Damageable>(target: &mut T, hit: T::Damage) -> DamageOutcome<T::Damage> {
    if target.is_dead() {
        return DamageOutcome { killed: false, overkill: None };
    }
    let overkill = target.apply_damage(hit);
    DamageOutcome { killed: target.is_dead(), overkill }
}

/// A value that fills up, such as a reload, a repair or a fuel gauge.
pub trait HasProgress {
    /// Fraction complete, from zero to one.
    fn progress(&self) -> f32;

    /// Whether the value has reached its goal. Nonfinite values count as empty.
    fn is_complete(&self) -> bool {
        fraction(self.progress()) >= 1.0
    }

    /// Whole percent complete, rounded down so that 100 means finished.
    fn percent(&self) -> u8 {
        (fraction(self.progress()) * 100.0) as u8
    }
}

pub(crate) fn fraction(value: f32) -> f32 {
    if value.is_finite() { value.clamp(0., 1.) } else { 0. }
}

// Large adjacent counts can round to the same float. Reserve 1.0 for a full meter.
pub(crate) fn count_fraction(count: u32, total: u32) -> f32 {
    if total == 0 {
        0.
    } else if count >= total {
        1.
    } else {
        (count as f32 / total as f32).min(1_f32.next_down())
    }
}

/// A delay counted in fixed ticks. Keep the counter in predicted state for
/// actions that the player's own copy can take early.
pub trait HasCooldown {
    /// Ticks left before the next use.
    fn remaining(&self) -> u32;

    /// Store a new count, including zero when ready.
    fn set_remaining(&mut self, ticks: u32);

    /// Ticks from one use to the next.
    fn duration(&self) -> u32;

    /// Whether the action is available this tick.
    fn ready(&self) -> bool {
        self.remaining() == 0
    }

    /// Start the full delay after a successful action.
    fn restart(&mut self) {
        self.set_remaining(self.duration());
    }

    /// Fraction of the delay elapsed. A ready action is always full.
    fn cooldown_progress(&self) -> f32 {
        let left = self.remaining();
        if left == 0 {
            return 1.;
        }
        let duration = self.duration();
        count_fraction(duration.saturating_sub(left), duration)
    }
}

/// Count down once per tick. Schedule in `FixedUpdate` before the action
/// that checks readiness and restarts the delay.
pub fn tick_cooldowns<T: HasCooldown + Component<Mutability = Mutable>>(timers: Query<&mut T>) {
    tick_cooldowns_filtered::<T, ()>(timers);
}

/// Like [`tick_cooldowns`], restricted to a Bevy query filter. Use
/// `tick_cooldowns_filtered::<Gun, Simulated>` on predicted weapons.
pub fn tick_cooldowns_filtered<T: HasCooldown + Component<Mutability = Mutable>, F: QueryFilter>(
    mut timers: Query<&mut T, F>,
) {
    for mut timer in &mut timers {
        let left = timer.remaining();
        if left > 0 {
            timer.set_remaining(left - 1);
        }
    }
}

/// A limited number of uses, such as shots in a magazine. Keep the count
/// between zero and capacity. The game decides when to replenish it.
pub trait HasCharges {
    /// Uses available now.
    fn charges(&self) -> u32;

    /// Uses available when full.
    fn capacity(&self) -> u32;

    /// Store a count within capacity.
    fn set_charges(&mut self, charges: u32);

    /// Whether no uses remain.
    fn is_empty(&self) -> bool {
        self.charges() == 0
    }

    /// Whether there is no room for another use.
    fn is_full(&self) -> bool {
        self.charges() >= self.capacity()
    }

    /// Spend the whole cost or leave the count alone. Zero always succeeds.
    fn try_consume(&mut self, cost: u32) -> bool {
        let Some(left) = self.charges().checked_sub(cost) else { return false };
        if cost > 0 {
            self.set_charges(left);
        }
        true
    }

    /// Add as many uses as fit and return the number actually added.
    fn replenish(&mut self, amount: u32) -> u32 {
        let current = self.charges();
        let added = amount.min(self.capacity().saturating_sub(current));
        if added > 0 {
            self.set_charges(current + added);
        }
        added
    }

    /// Restore all uses.
    fn refill(&mut self) {
        self.replenish(self.capacity());
    }
}

/// A temporary effect or phase measured in fixed ticks. Reaching zero
/// leaves it available for the game to inspect, renew or remove.
pub trait HasLifetime {
    /// Ticks until expiration.
    fn ticks_left(&self) -> u32;

    /// Store the new time left.
    fn set_ticks_left(&mut self, ticks: u32);

    /// Whether the lifetime has run out.
    fn expired(&self) -> bool {
        self.ticks_left() == 0
    }
}

/// Count down once in `FixedUpdate`, stopping at zero. Run on the copy in
/// charge for shared timers. Chain before the system handling expiration.
pub fn tick_lifetimes<T: HasLifetime + Component<Mutability = Mutable>>(mut timers: Query<&mut T>) {
    for mut timer in &mut timers {
        let left = timer.ticks_left();
        if left > 0 {
            timer.set_ticks_left(left - 1);
        }
    }
}

/// Despawn whole entities with expired timers. Only schedule this for
/// disposable entities, after any final actions or opportunities to renew.
pub fn despawn_expired<T: HasLifetime + Component>(timers: Query<(Entity, &T)>, mut commands: Commands) {
    for (entity, timer) in &timers {
        if timer.expired() {
            commands.entity(entity).despawn();
        }
    }
}

/// The only team with anyone alive, or `None` if several teams or nobody survived.
pub fn last_team_standing<'a, T: TeamMember + 'a, H: HasHealth + 'a>(
    entries: impl IntoIterator<Item = (&'a T, &'a H)>,
) -> Option<T::Team> {
    let mut survivors = entries.into_iter().filter(|(_, health)| !health.is_dead()).map(|(member, _)| member.team());
    let team = survivors.next()?;
    survivors.all(|other| team == other).then_some(team)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Seat(usize);

    impl PlayerOwned for Seat {
        fn player_slot(&self) -> usize {
            self.0
        }
    }

    struct Points(i32);

    impl Scored for Points {
        type Score = i32;

        fn score(&self) -> i32 {
            self.0
        }
    }

    struct Side(u8);

    impl TeamMember for Side {
        type Team = u8;

        fn team(&self) -> u8 {
            self.0
        }
    }

    struct Life(f32);

    impl HasHealth for Life {
        fn health_fraction(&self) -> f32 {
            self.0
        }
    }

    impl Damageable for Life {
        type Damage = f32;

        fn apply_damage(&mut self, hit: f32) -> Option<f32> {
            assert!(!self.is_dead());
            let excess = hit - self.0;
            self.0 = (self.0 - hit).max(0.);
            (excess > 0.).then_some(excess)
        }
    }

    #[test]
    fn only_the_killing_blow_counts_and_returns_its_excess() {
        let mut life = Life(1.);
        assert_eq!(damage(&mut life, 0.75), DamageOutcome { killed: false, overkill: None });
        assert_eq!(life.0, 0.25);
        assert_eq!(damage(&mut life, 0.75), DamageOutcome { killed: true, overkill: Some(0.5) });
        assert_eq!(damage(&mut life, 1.), DamageOutcome { killed: false, overkill: None });
        assert_eq!(damage(&mut Life(1.), 1.), DamageOutcome { killed: true, overkill: None });
    }

    #[derive(Component)]
    struct Charge(u32);

    impl HasCooldown for Charge {
        fn remaining(&self) -> u32 {
            self.0
        }

        fn set_remaining(&mut self, ticks: u32) {
            self.0 = ticks;
        }

        fn duration(&self) -> u32 {
            2
        }
    }

    #[test]
    fn a_restarted_cooldown_fills_once_and_stays_ready() {
        use bevy::prelude::{App, FixedUpdate};
        let mut app = App::new();
        app.add_systems(FixedUpdate, tick_cooldowns::<Charge>);
        let mut charge = Charge(0);
        charge.restart();
        let id = app.world_mut().spawn(charge).id();
        for (left, progress) in [(2, 0.), (1, 0.5), (0, 1.), (0, 1.)] {
            let charge = app.world().get::<Charge>(id).unwrap();
            assert_eq!(charge.remaining(), left);
            assert_eq!(charge.ready(), left == 0);
            assert_eq!(charge.cooldown_progress(), progress);
            app.world_mut().run_schedule(FixedUpdate);
        }
    }

    #[test]
    fn progress_reaches_one_hundred_only_at_completion() {
        struct Fill(f32);
        impl HasProgress for Fill {
            fn progress(&self) -> f32 {
                self.0
            }
        }
        for (value, percent) in [(f32::NAN, 0), (f32::INFINITY, 0), (-1., 0), (0.999, 99), (1., 100), (2., 100)] {
            assert_eq!(Fill(value).percent(), percent);
            assert_eq!(Fill(value).is_complete(), percent == 100);
        }
    }

    #[test]
    fn simultaneous_winners_use_the_scoreboard_order() {
        let race = FirstToScore(10);
        let rows = [(&Seat(0), &Points(9)), (&Seat(3), &Points(10)), (&Seat(2), &Points(10))];
        assert!(winning_player(&race, rows[..1].iter().copied()).is_none());
        assert_eq!(winning_player(&race, rows).unwrap().0, 2);
        assert_eq!(winning_player(&race, rows.into_iter().rev()).unwrap().0, 2);
        let ahead = [(&Seat(1), &Points(10)), (&Seat(5), &Points(11))];
        assert_eq!(winning_player(&race, ahead).unwrap().0, 5);
    }

    struct Magazine(u32);

    impl HasCharges for Magazine {
        fn charges(&self) -> u32 {
            self.0
        }

        fn capacity(&self) -> u32 {
            4
        }

        fn set_charges(&mut self, charges: u32) {
            assert_ne!(self.0, charges, "a no-op should not restart a recharge timer");
            self.0 = charges;
        }
    }

    #[test]
    fn charges_are_spent_in_full_and_replenished_only_up_to_capacity() {
        let mut magazine = Magazine(2);
        assert!(!magazine.is_empty());
        assert!(!magazine.is_full());
        assert!(!magazine.try_consume(3));
        assert_eq!(magazine.charges(), 2);
        assert_eq!(magazine.replenish(u32::MAX), 2);
        assert!(magazine.is_full());
        assert_eq!(magazine.replenish(1), 0);
        assert!(magazine.try_consume(4));
        assert!(magazine.is_empty());
        assert!(magazine.try_consume(0));
        assert!(!magazine.try_consume(1));
        assert_eq!(magazine.replenish(1), 1);
        assert_eq!(magazine.charges(), 1);
        magazine.refill();
        assert_eq!(magazine.charges(), 4);
    }

    #[derive(Component)]
    struct Spark(u32);

    impl HasLifetime for Spark {
        fn ticks_left(&self) -> u32 {
            self.0
        }

        fn set_ticks_left(&mut self, ticks: u32) {
            self.0 = ticks;
        }
    }

    #[test]
    fn zero_lifetime_waits_for_cleanup_and_can_be_renewed() {
        use bevy::prelude::{App, FixedPostUpdate, FixedUpdate};
        let mut app = App::new();
        app.add_systems(FixedUpdate, tick_lifetimes::<Spark>).add_systems(FixedPostUpdate, despawn_expired::<Spark>);
        let world = app.world_mut();
        let old = world.spawn(Spark(0)).id();
        let new = world.spawn(Spark(2)).id();
        world.run_schedule(FixedUpdate);
        assert!(world.get::<Spark>(old).unwrap().expired());
        assert_eq!(world.get::<Spark>(new).unwrap().ticks_left(), 1);
        world.run_schedule(FixedPostUpdate);
        assert!(world.get_entity(old).is_err());
        world.run_schedule(FixedUpdate);
        assert!(world.get::<Spark>(new).unwrap().expired());
        world.get_mut::<Spark>(new).unwrap().set_ticks_left(1);
        world.run_schedule(FixedPostUpdate);
        assert_eq!(world.get::<Spark>(new).unwrap().ticks_left(), 1);
        world.run_schedule(FixedUpdate);
        world.run_schedule(FixedPostUpdate);
        assert!(world.get_entity(new).is_err());
    }

    #[test]
    fn standings_put_higher_scores_first_then_lower_slots() {
        let rows = [(&Seat(5), &Points(3)), (&Seat(1), &Points(-1)), (&Seat(2), &Points(3))];
        let expected = [(2, 3), (5, 3), (1, -1)];
        assert_eq!(standings(rows), expected);
        assert_eq!(standings(rows.into_iter().rev()), expected);
        assert!(scoreboard::<Seat, Points>([]).is_empty());
    }

    #[test]
    fn allies_share_points_and_only_take_friendly_fire_when_enabled() {
        let rows = [(&Side(1), &Points(3)), (&Side(2), &Points(7)), (&Side(1), &Points(-1))];
        assert_eq!(team_score(1, rows), 2);
        assert_eq!(team_score(2, rows), 7);
        assert_eq!(team_score(3, rows), 0);
        assert!(!can_damage(&Side(1), &Side(1), false));
        assert!(can_damage(&Side(1), &Side(1), true));
        assert!(can_damage(&Side(1), &Side(2), false));
    }

    #[test]
    fn a_team_survives_as_long_as_one_member_has_health() {
        assert!(!Life(1.).is_injured());
        assert!(Life(0.5).is_injured());
        assert!(Life(0.).is_dead());
        let mut health = [Life(1.), Life(0.5), Life(1.)];
        let sides = [Side(1), Side(2), Side(2)];
        assert_eq!(last_team_standing(sides.iter().zip(&health)), None);
        health[0] = Life(0.);
        assert_eq!(last_team_standing(sides.iter().zip(&health)), Some(2));
        health[2] = Life(0.);
        assert_eq!(last_team_standing(sides.iter().zip(&health)), Some(2));
        health[1] = Life(0.);
        assert_eq!(last_team_standing(sides.iter().zip(&health)), None);
    }
}
