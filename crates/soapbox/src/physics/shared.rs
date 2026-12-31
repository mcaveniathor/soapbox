use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use super::avian::prelude::*;
use super::{Direction, Vector};

#[path = "projectiles.rs"]
mod projectiles;
pub use projectiles::{FlyingProjectile, Projectile, ProjectileEnd, ProjectileHit, Projectiles};

pub(crate) struct PhysicsPlugin {
    /// Whether anyone could be watching, unlike on a dedicated server.
    pub looks: bool,
}

impl Plugin for PhysicsPlugin {
    fn build(&self, app: &mut App) {
        #[cfg(not(feature = "multiplayer"))]
        app.add_plugins(PhysicsPlugins::default());
        #[cfg(feature = "multiplayer")]
        {
            use super::avian::physics_transform::PhysicsTransformPlugin;
            app.add_plugins(super::lightyear_avian::plugin::LightyearAvianPlugin::default())
                .add_plugins(PhysicsPlugins::default().build().disable::<PhysicsTransformPlugin>())
                .add_systems(
                    FixedPostUpdate,
                    (rewind::remember, nearby::choose.run_if(crate::multiplayer::in_charge))
                        .after(PhysicsSystems::Writeback),
                )
                .add_systems(RunFixedMainLoop, jumps::show_at_once.in_set(RunFixedMainLoopSystems::AfterFixedMainLoop));
        }
        projectiles::plugin(app, self.looks);
    }
}

#[cfg(feature = "multiplayer")]
pub use jumps::AppPhysicsExt;

#[cfg(feature = "multiplayer")]
mod jumps {
    use lightyear::prediction::correction::{PreviousVisual, VisualCorrection};
    use lightyear::prelude::{AppInterpolationExt, InterpolationFns};

    use super::super::lightyear_avian::types::position_rotation::hermite;
    use super::*;

    /// All that is smoothed about a body. Leaving one out would stop it from arriving.
    type Moving = (Position, Rotation, LinearVelocity, AngularVelocity);

    /// What a game can say about its physics.
    pub trait AppPhysicsExt {
        /// Things that move further than this between two updates jumped: show
        /// them where they are now, instead of gliding there through whatever is
        /// in between. For teleports, doors to another part of the world and
        /// respawns.
        ///
        /// Choose a distance that nothing covers by moving, not even when some
        /// updates are lost. Without this, everything glides, except that a
        /// player's own body doesn't when the copy in charge moves it far away.
        fn show_jumps_at_once<const DISTANCE: u32>(&mut self) -> &mut Self;
    }

    impl AppPhysicsExt for App {
        fn show_jumps_at_once<const DISTANCE: u32>(&mut self) -> &mut Self {
            // Lightyear's own rule for these four has a priority of 4.
            self.interpolate_bundle_with_priority::<Moving>(
                5,
                InterpolationFns::interpolate_with_context(|from: Moving, to: Moving, when| {
                    if from.0.distance(to.0.0) > DISTANCE as f32 { to } else { hermite(from, to, when) }
                }),
            )
        }
    }

    /// How far off a player's copy can be about its own movement, in seconds of it.
    const LAG: f32 = 0.5;

    /// When the copy in charge corrects a player's own position, lightyear hides
    /// the small jump by gliding there. After a respawn or a teleport they would
    /// glide across the whole map, so show those at once.
    ///
    /// This is after the ticks of the frame, because lightyear compares the two
    /// places at its end. Something can also jump in one of those ticks.
    pub fn show_at_once(
        corrected: Query<(
            Entity,
            &Position,
            &PreviousVisual<Position>,
            Option<&LinearVelocity>,
            Option<&PreviousVisual<LinearVelocity>>,
        )>,
        mut commands: Commands,
    ) {
        for (entity, now, before, velocity, velocity_before) in &corrected {
            let speed = velocity.map_or(0.0, |v| v.length()).max(velocity_before.map_or(0.0, |v| v.0.length()));
            if now.distance(before.0.0) > speed * LAG {
                commands.entity(entity).remove::<(
                    PreviousVisual<Position>,
                    PreviousVisual<Rotation>,
                    // What was left of an earlier correction.
                    VisualCorrection<Position>,
                    VisualCorrection<Rotation>,
                )>();
            }
        }
    }
}

/// Only send this to players who own something within this distance. In a big
/// world with many players, it keeps what each of them downloads small, and
/// nobody can cheat by looking at what is far away.
///
/// Put it on the copy in charge, next to `Replicate`. On a player's copy, it
/// is despawned when they get too far away and spawned again when they come
/// back. Players always get what they own, and those who own nothing with a
/// `Position` at the moment get everything.
#[cfg(feature = "multiplayer")]
#[derive(Component, Clone, Copy, PartialEq, Debug)]
#[require(nearby::Hidden)]
pub struct OnlyNearby(pub f32);

/// Whether [`OnlyNearby`] keeps this from the player with this connection.
#[cfg(feature = "multiplayer")]
pub(crate) fn is_hidden(world: &World, thing: Entity, link: Entity) -> bool {
    world.get::<nearby::Hidden>(thing).is_some_and(|hidden| hidden.contains(link))
}

#[cfg(feature = "multiplayer")]
mod nearby {
    use bevy::platform::collections::{HashMap, HashSet};
    use lightyear::prelude::{ControlledBy, VisibilityExt};

    use super::*;
    use crate::multiplayer::Player;

    /// The connections it isn't sent to.
    #[derive(Component, Default)]
    pub struct Hidden(HashSet<Entity>);

    impl Hidden {
        pub fn contains(&self, link: Entity) -> bool {
            self.0.contains(&link)
        }
    }

    /// Ticks between two looks at who is where.
    const EVERY: u32 = 8;
    /// Once sent, it can be this much further away, or it would come and go at the edge.
    const SLACK: f32 = 1.1;

    pub fn choose(
        mut things: Query<(Entity, &OnlyNearby, &Position, Option<&ControlledBy>, &mut Hidden)>,
        new: Query<(), Added<OnlyNearby>>,
        owned: Query<(&Position, &ControlledBy)>,
        players: Query<&Player>,
        mut tick: Local<u32>,
        mut commands: Commands,
    ) {
        *tick = tick.wrapping_add(1);
        if !tick.is_multiple_of(EVERY) && new.is_empty() {
            return;
        }
        let mut places: HashMap<Entity, Vec<Vector>> = HashMap::default();
        for (at, by) in &owned {
            places.entry(by.owner).or_default().push(at.0);
        }
        for (thing, reach, at, by, mut hidden) in &mut things {
            // Forget connections that are gone.
            hidden.0.retain(|link| players.iter().any(|p| p.link == Some(*link)));
            for link in players.iter().filter(|p| !p.host).filter_map(|p| p.link) {
                let was_hidden = hidden.0.contains(&link);
                let reach = if was_hidden { reach.0 } else { reach.0 * SLACK };
                let close = |places: &Vec<Vector>| places.iter().any(|p| p.distance_squared(at.0) <= reach * reach);
                let show = by.is_some_and(|by| by.owner == link) || places.get(&link).is_none_or(close);
                if show && was_hidden {
                    hidden.0.remove(&link);
                    commands.gain_visibility(thing, link);
                } else if !show && !was_hidden {
                    hidden.0.insert(link);
                    commands.lose_visibility(thing, link);
                }
            }
        }
    }
}

/// Something players shoot at while it moves, such as another player. It also
/// needs a `Collider` on the same entity. Put it on every copy of the game,
/// though only the copy in charge uses it.
///
/// Everyone sees others a little in the past, because news takes time to
/// arrive. [`Shots`] judges a shot by where its target was on the shooter's
/// screen.
#[derive(Component, Default, Clone, Copy, Debug)]
#[cfg_attr(feature = "multiplayer", require(rewind::Past))]
pub struct Shootable;

/// What a shot hit.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Hit {
    /// The entity with the collider.
    pub entity: Entity,
    /// How far the shot went.
    pub distance: f32,
    /// Which way the surface faces.
    pub normal: Vector,
}

/// Fires rays, which arrive at once. For shots that take time, there is
/// [`Projectiles`]. Use it in the rules, in `FixedUpdate` or later in the same
/// tick, and it gives the right answer on the shooter's copy and on the copy
/// in charge.
#[derive(SystemParam)]
pub struct Shots<'w, 's> {
    space: SpatialQuery<'w, 's>,
    #[cfg(feature = "multiplayer")]
    past: rewind::Rewind<'w, 's>,
}

impl Shots<'_, '_> {
    /// The first thing in the way of a shot. `shooter` is what the player
    /// moves, which has to come from [`Player::owns`](crate::multiplayer::Player::owns)
    /// in a game with multiplayer. The shot goes through it.
    #[cfg_attr(not(feature = "multiplayer"), allow(rustdoc::broken_intra_doc_links))]
    pub fn ray(&self, shooter: Entity, from: Vector, towards: Direction, reach: f32) -> Option<Hit> {
        self.ray_filtered(shooter, from, towards, reach, &SpatialQueryFilter::default())
    }

    /// Like [`ray`](Self::ray), but only for what `filter` lets through.
    pub fn ray_filtered(
        &self,
        shooter: Entity,
        from: Vector,
        towards: Direction,
        reach: f32,
        filter: &SpatialQueryFilter,
    ) -> Option<Hit> {
        self.cast(shooter, from, towards, reach, filter, &|_| false)
    }

    /// The shot also goes through whatever it `passes`.
    fn cast(
        &self,
        shooter: Entity,
        from: Vector,
        towards: Direction,
        reach: f32,
        filter: &SpatialQueryFilter,
        passes: &dyn Fn(Entity) -> bool,
    ) -> Option<Hit> {
        #[cfg(feature = "multiplayer")]
        let sees = self.past.seen_by(shooter);
        let now = self.space.cast_ray_predicate(from, towards, reach, true, filter, &|entity| {
            #[cfg(feature = "multiplayer")]
            if sees.is_some() && self.past.has(entity) {
                return false;
            }
            entity != shooter && !passes(entity)
        });
        let now = now.map(|hit| Hit { entity: hit.entity, distance: hit.distance, normal: hit.normal });
        #[cfg(feature = "multiplayer")]
        if let Some(when) = sees {
            // Whatever is in front of them now also stopped the shot then.
            let reach = now.map_or(reach, |hit| hit.distance);
            return self.past.ray(when, shooter, from, towards, reach, filter).or(now);
        }
        now
    }
}

#[cfg(feature = "multiplayer")]
mod rewind {
    //! Where things were.

    use std::collections::VecDeque;

    use lightyear::connection::host::HostClient;
    use lightyear::interpolation::plugin::InterpolationDelay;
    use lightyear::prelude::{ControlledBy, LocalTimeline, Tick};

    use super::*;
    use crate::multiplayer::Session;

    /// The longest delay that shots make up for. Beyond it, players would be
    /// hit long after they got behind a wall.
    const REMEMBER: usize = 32;

    /// Where something was in the last ticks, oldest first.
    #[derive(Component, Default, Clone, Debug)]
    pub struct Past(VecDeque<(Tick, Position, Rotation)>);

    pub(super) fn remember(
        mut things: Query<(&mut Past, &Position, &Rotation)>,
        time: Res<LocalTimeline>,
        session: Res<Session>,
    ) {
        if !(session.in_charge() && session.online()) {
            return;
        }
        for (mut past, position, rotation) in &mut things {
            if past.0.len() == REMEMBER {
                past.0.pop_front();
            }
            past.0.push_back((time.tick(), *position, *rotation));
        }
    }

    impl Past {
        /// Where it was at a moment between two ticks. Before the oldest that
        /// is known, that one counts.
        fn at(&self, (tick, part): (Tick, f32)) -> Option<(Position, Rotation)> {
            let next = self.0.iter().position(|(t, ..)| *t > tick)?;
            let &(_, end, end_rotation) = &self.0[next];
            let Some(&(_, start, start_rotation)) = next.checked_sub(1).map(|i| &self.0[i]) else {
                return Some((end, end_rotation));
            };
            Some((Position(start.0.lerp(end.0, part)), start_rotation.slerp(end_rotation, part)))
        }
    }

    #[derive(SystemParam)]
    pub struct Rewind<'w, 's> {
        session: Res<'w, Session>,
        time: Res<'w, LocalTimeline>,
        owners: Query<'w, 's, &'static ControlledBy>,
        delays: Query<'w, 's, &'static InterpolationDelay, Without<HostClient>>,
        things: Query<'w, 's, (Entity, &'static Collider, &'static Past, Option<&'static CollisionLayers>)>,
    }

    impl Rewind<'_, '_> {
        /// The moment a player sees everyone else at, if that isn't now.
        pub fn seen_by(&self, shooter: Entity) -> Option<(Tick, f32)> {
            if !self.session.in_charge() {
                return None;
            }
            let delay = self.delays.get(self.owners.get(shooter).ok()?.owner).ok()?;
            Some(delay.tick_and_overstep(self.time.tick()))
        }

        pub fn has(&self, entity: Entity) -> bool {
            self.things.contains(entity)
        }

        pub fn ray(
            &self,
            when: (Tick, f32),
            shooter: Entity,
            from: Vector,
            towards: Direction,
            reach: f32,
            filter: &SpatialQueryFilter,
        ) -> Option<Hit> {
            self.things
                .iter()
                .filter(|(entity, _, _, layers)| {
                    *entity != shooter && filter.test(*entity, layers.copied().unwrap_or_default())
                })
                .filter_map(|(entity, collider, past, _)| {
                    let (position, rotation) = past.at(when)?;
                    let (distance, normal) =
                        collider.cast_ray(position.0, rotation, from, towards.into(), reach, true)?;
                    Some(Hit { entity, distance, normal })
                })
                .min_by(|a, b| a.distance.total_cmp(&b.distance))
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn the_past_is_known_between_ticks() {
            let at = |x: f32| Position(Vector::X * x);
            let mut past = Past::default();
            for tick in 10..14 {
                past.0.push_back((Tick(tick), at(tick as f32), Rotation::default()));
            }
            assert_eq!(past.at((Tick(11), 0.25)).unwrap().0, at(11.25));
            assert_eq!(past.at((Tick(3), 0.5)).unwrap().0, at(10.0), "too long ago to know");
            assert_eq!(past.at((Tick(13), 0.0)), None, "hasn't happened");
        }
    }
}
