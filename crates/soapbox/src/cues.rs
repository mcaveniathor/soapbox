//! Cues: things that happen once and that players should notice, such as a
//! shot or a hit.
//!
//! The rules say that it happened, and each copy of the game shows it once:
//!
//! ```
//! # use soapbox::prelude::*;
//! # #[cfg(feature = "multiplayer")]
//! # use serde::{Deserialize, Serialize};
//! // A game with multiplayer also derives `Serialize` and `Deserialize`.
//! # #[cfg(feature = "multiplayer")]
//! # #[derive(Serialize, Deserialize, Clone, Debug)]
//! # struct Shot { from: Vec2, to: Vec2 }
//! # #[cfg(not(feature = "multiplayer"))]
//! #[derive(Clone, Debug)]
//! struct Shot {
//!     from: Vec2,
//!     to: Vec2,
//! }
//! # #[derive(Component)]
//! # struct Gun;
//!
//! // With the rules, in every copy of the game.
//! fn rules(app: &mut App) {
//!     app.add_cue::<Shot>().add_systems(FixedUpdate, shoot);
//! }
//!
//! fn shoot(guns: Query<Entity, With<Gun>>, mut commands: Commands) {
//!     for shooter in &guns {
//!         commands.play_cue(shooter, Shot { from: Vec2::ZERO, to: Vec2::X });
//!     }
//! }
//!
//! // With the looks, which a server doesn't have.
//! fn looks(app: &mut App) {
//!     app.add_observer(|shot: On<Cue<Shot>>| info!("{:?} fired {:?}", shot.by, shot.what));
//! }
//! ```
//!
//! The feature `feel` has what such an observer usually does: shake the
//! camera, rumble, flash, throw particles and play a sound.
//!
//! # Online
//!
//! Every player gets each cue once, whatever the network does:
//!
//! - A player's own copy plays what they do at once, without waiting for the
//!   network. It doesn't play it again when the copy in charge confirms it, or
//!   when it works out the last few ticks again to correct a mistake.
//! - The others play it when they see that moment, which is a little later, so
//!   it fits what is on their screen.
//! - If only the copy in charge knew, such as who was hit, everyone hears it
//!   from there.
//!
//! If a player's copy was wrong about what they did, they may see something that
//! didn't happen, but the others don't.
//!
//! Play cues from the rules, in `FixedUpdate`. In other schedules the copies
//! can't tell that they mean the same thing, so only do it there with
//! `.run_if(in_charge)`. Cues are for looks and sounds: whoever joins later
//! doesn't get old ones, so don't keep a score with them.

use bevy::app::{RunFixedMainLoop, RunFixedMainLoopSystems};
use bevy::prelude::*;

#[cfg(feature = "multiplayer")]
pub(crate) use online::plugin;

/// What a type needs to be played as a cue: `Clone`, and in a game with
/// multiplayer also `Serialize` and `Deserialize`. It is implemented for every
/// type that has them.
///
/// Entities in it are not translated between copies of the game. Use
/// [`Cue::by`] for the one that matters, and places or numbers for others.
#[cfg(feature = "multiplayer")]
pub trait CueData: Clone + serde::Serialize + serde::de::DeserializeOwned + Send + Sync + 'static {}
#[cfg(feature = "multiplayer")]
impl<C: Clone + serde::Serialize + serde::de::DeserializeOwned + Send + Sync + 'static> CueData for C {}

/// What a type needs to be played as a cue: `Clone`, and in a game with
/// multiplayer also `Serialize` and `Deserialize`. It is implemented for every
/// type that has them.
#[cfg(not(feature = "multiplayer"))]
pub trait CueData: Clone + Send + Sync + 'static {}
#[cfg(not(feature = "multiplayer"))]
impl<C: Clone + Send + Sync + 'static> CueData for C {}

/// Triggered once on every copy of the game that has a player, when a cue
/// should be seen and heard. It comes between `FixedUpdate` and `Update`.
#[derive(Event, Clone, Debug)]
pub struct Cue<C: Send + Sync + 'static> {
    /// What happened.
    pub what: C,
    /// What did it, or what it happened to, as the rules said. It may be gone
    /// already, and is `None` if this copy never knew it.
    pub by: Option<Entity>,
    /// Whether that is something this copy's own player moves. Shake the camera
    /// for those, and not for everything that happens somewhere.
    #[cfg(feature = "multiplayer")]
    pub mine: bool,
}

/// Registering cues.
pub trait AppCueExt {
    /// Let the rules play this kind of cue. Do it next to them, because a
    /// server needs it too. With multiplayer, every copy has to register the
    /// same ones, in the same order.
    fn add_cue<C: CueData>(&mut self) -> &mut Self;
}

impl AppCueExt for App {
    fn add_cue<C: CueData>(&mut self) -> &mut Self {
        self.init_resource::<Cues<C>>()
            .add_systems(RunFixedMainLoop, show::<C>.in_set(RunFixedMainLoopSystems::AfterFixedMainLoop));
        #[cfg(feature = "multiplayer")]
        online::add::<C>(self);
        self
    }
}

/// Playing cues.
pub trait CueCommands {
    /// Play a cue on every copy of the game, from the rules in `FixedUpdate`.
    ///
    /// `by` is what did it or what it happened to, or `None`. If it is
    /// something a player moves, their copy recognises what it already played.
    ///
    /// # Panics
    ///
    /// If it wasn't registered with [`add_cue`](AppCueExt::add_cue).
    fn play_cue<C: CueData>(&mut self, by: impl Into<Option<Entity>>, what: C);
}

impl CueCommands for Commands<'_, '_> {
    fn play_cue<C: CueData>(&mut self, by: impl Into<Option<Entity>>, what: C) {
        let by = by.into();
        self.queue(move |world: &mut World| {
            assert!(
                world.contains_resource::<Cues<C>>(),
                "add `app.add_cue::<{0}>()` to the rules before playing {0}",
                std::any::type_name::<C>()
            );
            #[cfg(feature = "multiplayer")]
            if !online::tell(world, by, &what) {
                return;
            }
            let cue = Cue {
                #[cfg(feature = "multiplayer")]
                mine: online::mine(world, by),
                what,
                by,
            };
            world.resource_mut::<Cues<C>>().due.push(cue);
        });
    }
}

/// The cues of one kind that this copy still has to do something with.
#[derive(Resource)]
struct Cues<C: Send + Sync + 'static> {
    /// To be shown this frame.
    due: Vec<Cue<C>>,
    /// Played here before the copy in charge said so.
    #[cfg(feature = "multiplayer")]
    early: online::Early,
    /// From the copy in charge, for when this copy's screen gets there.
    #[cfg(feature = "multiplayer")]
    later: Vec<online::Later<C>>,
}

impl<C: Send + Sync + 'static> Default for Cues<C> {
    fn default() -> Self {
        Self {
            due: Vec::new(),
            #[cfg(feature = "multiplayer")]
            early: default(),
            #[cfg(feature = "multiplayer")]
            later: Vec::new(),
        }
    }
}

fn show<C: CueData>(mut cues: ResMut<Cues<C>>, mut commands: Commands) {
    for cue in cues.due.drain(..) {
        commands.trigger(cue);
    }
}

#[cfg(feature = "multiplayer")]
mod online {
    use std::time::Duration;

    use bevy::ecs::entity::MapEntities;
    use lightyear::connection::client_of::ClientOf;
    use lightyear::connection::host::HostClient;
    use lightyear::prelude::*;
    use serde::{Deserialize, Serialize};

    use super::*;
    use crate::multiplayer::{Player, Session};

    /// The channel for cues. They all arrive, and one that is lost and sent
    /// again doesn't hold up the others.
    struct Unordered;

    pub(crate) fn plugin(app: &mut App) {
        app.add_channel::<Unordered>(ChannelSettings {
            mode: ChannelMode::UnorderedReliable(ReliableSettings::default()),
            ..default()
        })
        .add_direction(NetworkDirection::ServerToClient);
    }

    /// What is sent. A type of its own, so that a game can also send the same
    /// type as a message.
    #[derive(Serialize, Deserialize, Clone)]
    struct Told<C> {
        what: C,
        by: Option<Entity>,
        tick: u32,
    }

    impl<C> MapEntities for Told<C> {
        fn map_entities<M: EntityMapper>(&mut self, mapper: &mut M) {
            self.by.map_entities(mapper);
        }
    }

    /// How many ticks apart a player's copy and the copy in charge can be about
    /// when the player did something. They differ when input arrives late.
    const APART: u32 = 16;
    /// How many ticks to wait for word from the copy in charge.
    const FORGET_AFTER: u32 = 1000;
    /// The longest to wait until the screen gets to a cue.
    const LATEST: Duration = Duration::from_secs(1);

    /// When this copy played cues early, and by what.
    #[derive(Default)]
    pub(super) struct Early(Vec<(u32, Option<Entity>)>);

    impl Early {
        fn add(&mut self, tick: u32, by: Option<Entity>) {
            self.0.retain(|(then, _)| then.abs_diff(tick) < FORGET_AFTER);
            self.0.push((tick, by));
        }

        /// Whether one of them is this cue. Each only counts once.
        fn take(&mut self, tick: u32, by: Option<Entity>) -> bool {
            let same = self.0.iter().enumerate().filter(|(_, (then, who))| *who == by && then.abs_diff(tick) <= APART);
            let nearest = same.min_by_key(|(_, (then, _))| then.abs_diff(tick)).map(|(i, _)| i);
            nearest.map(|i| self.0.remove(i)).is_some()
        }
    }

    pub(super) struct Later<C: Send + Sync + 'static> {
        tick: u32,
        since: Duration,
        cue: Cue<C>,
    }

    pub(super) fn add<C: CueData>(app: &mut App) {
        app.register_message::<Told<C>>().add_map_entities().add_direction(NetworkDirection::ServerToClient);
        app.add_systems(PreUpdate, hear::<C>.after(MessageSystems::Receive))
            .add_systems(
                RunFixedMainLoop,
                catch_up::<C>.in_set(RunFixedMainLoopSystems::AfterFixedMainLoop).before(show::<C>),
            )
            // The clock of a player's copy jumps when it is far off.
            .add_observer(|shift: On<LocalTimelineShift>, mut cues: ResMut<Cues<C>>| {
                for (tick, _) in &mut cues.early.0 {
                    *tick = tick.saturating_add_signed(shift.delta);
                }
            });
    }

    /// Tell the others, or remember not to listen when this copy is told.
    /// Returns whether to show it here.
    pub(super) fn tell<C: CueData>(world: &mut World, by: Option<Entity>, what: &C) -> bool {
        // These ticks were played before.
        if world.contains_resource::<Rollback>() {
            return false;
        }
        let tick = world.resource::<LocalTimeline>().tick().0;
        let session = *world.resource::<Session>();
        if session == Session::Joined {
            world.resource_mut::<Cues<C>>().early.add(tick, by);
        }
        if session.in_charge() {
            let links: Vec<Entity> = world.query::<&Player>().iter(world).filter_map(|p| p.link).collect();
            for link in links {
                // Who can't see it shouldn't learn about it this way.
                if by.is_some_and(|by| hidden(world, by, link)) {
                    continue;
                }
                let Ok(mut link) = world.get_entity_mut(link) else { continue };
                if !link.contains::<HostClient>()
                    && let Some(mut sender) = link.get_mut::<MessageSender<Told<C>>>()
                {
                    sender.send::<Unordered>(Told { what: what.clone(), by, tick });
                }
            }
        }
        session != Session::Dedicated
    }

    fn hidden(world: &World, thing: Entity, link: Entity) -> bool {
        #[cfg(feature = "physics-2d")]
        if crate::physics::d2::is_hidden(world, thing, link) {
            return true;
        }
        #[cfg(feature = "physics-3d")]
        if crate::physics::d3::is_hidden(world, thing, link) {
            return true;
        }
        let _ = (world, thing, link);
        false
    }

    pub(super) fn mine(world: &World, by: Option<Entity>) -> bool {
        by.is_some_and(|by| world.get::<Controlled>(by).is_some())
    }

    /// Sort out what the copy in charge says.
    fn hear<C: CueData>(
        mut links: Query<&mut MessageReceiver<Told<C>>, Without<ClientOf>>,
        mut cues: ResMut<Cues<C>>,
        controlled: Query<(), With<Controlled>>,
        session: Res<Session>,
        time: Res<Time<Real>>,
    ) {
        if *session != Session::Joined && !(cues.early.0.is_empty() && cues.later.is_empty()) {
            // Left over from a match that is over.
            cues.early.0.clear();
            cues.later.clear();
        }
        for mut receiver in &mut links {
            for Told { what, by, tick } in receiver.receive() {
                let by = by.filter(|by| *by != Entity::PLACEHOLDER);
                if !cues.early.take(tick, by) {
                    let mine = by.is_some_and(|by| controlled.contains(by));
                    cues.later.push(Later { tick, since: time.elapsed(), cue: Cue { what, by, mine } });
                }
            }
        }
    }

    /// Others are shown a little in the past, so what they do has to wait for
    /// that moment, or a shot would be seen before the gun points that way.
    fn catch_up<C: CueData>(mut cues: ResMut<Cues<C>>, seen: Res<InterpolationTimeline>, time: Res<Time<Real>>) {
        if cues.later.is_empty() {
            return;
        }
        let now = seen.is_synced().then(|| seen.tick().0);
        let cues = &mut *cues;
        let there = |l: &mut Later<C>| now.is_none_or(|now| l.tick <= now) || time.elapsed() >= l.since + LATEST;
        let mut there: Vec<_> = cues.later.extract_if(.., there).collect();
        there.sort_by_key(|l| l.tick);
        cues.due.extend(there.into_iter().map(|l| l.cue));
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn each_early_cue_answers_for_one() {
            let (me, other) = (Entity::from_raw_u32(1), Entity::from_raw_u32(2));
            let mut early = Early::default();
            early.add(100, me);
            early.add(104, me);
            assert!(!early.take(100, other), "someone else's");
            assert!(!early.take(150, me), "too long after");
            // The copy in charge got the input a tick late.
            assert!(early.take(105, me));
            assert_eq!(early.0, [(100, me)], "the nearest one counts");
            assert!(early.take(101, me));
            assert!(!early.take(101, me), "that was both");
        }

        #[test]
        fn what_is_never_confirmed_is_forgotten() {
            let mut early = Early::default();
            early.add(100, None);
            early.add(100 + FORGET_AFTER, None);
            assert_eq!(early.0.len(), 1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(feature = "multiplayer", derive(serde::Serialize, serde::Deserialize))]
    #[derive(Clone)]
    struct Bang(u32);

    #[derive(Resource, Default)]
    struct Heard(Vec<u32>);

    #[test]
    fn a_cue_plays_once_and_in_order() {
        let mut app = crate::Game::new("test", "Test", "1").build_headless();
        app.add_cue::<Bang>().init_resource::<Heard>();
        app.add_observer(|bang: On<Cue<Bang>>, mut heard: ResMut<Heard>| heard.0.push(bang.what.0));
        // Bevy's runner does this, which a test goes without.
        app.finish();
        app.cleanup();
        app.update();
        let mut commands = app.world_mut().commands();
        commands.play_cue(None, Bang(1));
        commands.play_cue(Entity::PLACEHOLDER, Bang(2));
        app.world_mut().flush();
        for _ in 0..3 {
            app.update();
        }
        assert_eq!(app.world().resource::<Heard>().0, [1, 2]);
    }
}
