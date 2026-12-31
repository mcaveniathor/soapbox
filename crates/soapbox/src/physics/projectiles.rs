//! Shots that take time to arrive, and fall on the way if the game wants that.

use bevy::platform::collections::{HashMap, HashSet};
use bevy::prelude::*;

use super::super::avian::prelude::*;
use super::super::{Vector, point_along};
use super::{Shootable, Shots};
#[cfg(feature = "multiplayer")]
use crate::multiplayer::{Session, Simulated};

/// Ticks for which one that has ended is still listed, so that copies which
/// see the shooter in the past still see where it went.
const KEEP: u32 = 32;
/// Copies that never drew one don't show its end either, this many ticks after it.
const NEWS: f32 = 16.0;

/// What a shooter launches with [`Projectiles::launch`].
#[derive(Clone, Copy, PartialEq, Debug, Reflect)]
#[cfg_attr(feature = "multiplayer", derive(serde::Serialize, serde::Deserialize))]
pub struct Projectile {
    /// Where it starts.
    pub from: Vector,
    /// Which way it goes, and how far in a second.
    pub velocity: Vector,
    /// How much of the game's [`Gravity`] pulls at it. It flies straight with 0.
    pub gravity_scale: f32,
    /// After this many seconds it is gone, if it hits nothing.
    pub lifetime: f32,
    /// Whatever the game wants to know about it when it is drawn or hits
    /// something, such as which weapon it came from.
    pub kind: u8,
}

impl Projectile {
    /// It flies straight, for at most 5 seconds.
    pub fn new(from: Vector, velocity: Vector) -> Self {
        Self { from, velocity, gravity_scale: 0.0, lifetime: 5.0, kind: 0 }
    }

    /// Let it fall. With 1 it falls like everything else that has a `RigidBody`.
    pub fn with_gravity(self, scale: f32) -> Self {
        Self { gravity_scale: scale, ..self }
    }

    /// See [`lifetime`](Self::lifetime).
    pub fn with_lifetime(self, seconds: f32) -> Self {
        Self { lifetime: seconds, ..self }
    }

    /// See [`kind`](Self::kind).
    pub fn with_kind(self, kind: u8) -> Self {
        Self { kind, ..self }
    }

    /// Where it is this many seconds after its start, if nothing is in the way.
    /// `gravity` is the game's [`Gravity`]. Good for showing where a throw will land.
    pub fn at(&self, gravity: Vector, seconds: f32) -> Vector {
        self.from + self.velocity * seconds + gravity * (self.gravity_scale * seconds * seconds / 2.0)
    }

    /// How fast it goes by then.
    pub fn velocity_at(&self, gravity: Vector, seconds: f32) -> Vector {
        self.velocity + gravity * (self.gravity_scale * seconds)
    }
}

/// What someone has in the air. Put it on what the player moves, next to
/// [`Player::owns`](crate::multiplayer::Player::owns) in a game with
/// multiplayer, and launch from the rules in `FixedUpdate`:
///
/// With multiplayer, this system uses the game's `Steer` input. Its `fire`
/// flag requests a shot and `towards` is the aim vector in the game's dimension.
///
/// ```no_run
/// # #[cfg(feature = "multiplayer")] {
/// # use soapbox::prelude::*;
/// # #[cfg(feature = "physics-3d")]
/// # use soapbox::physics::d3::{Projectile, Projectiles, avian::prelude::Position};
/// # #[cfg(feature = "physics-3d")]
/// # type Aim = Vec3;
/// # #[cfg(not(feature = "physics-3d"))]
/// # type Aim = Vec2;
/// # #[derive(serde::Serialize, serde::Deserialize, Reflect, Clone, PartialEq, Debug, Default, MapEntities)]
/// # struct Steer { fire: bool, towards: Aim }
/// fn shoot(mut guns: Query<(&Position, &ActionState<Steer>, &mut Projectiles), Simulated>) {
///     for (from, input, mut projectiles) in &mut guns {
///         if input.0.fire && let Some(aim) = input.0.towards.try_normalize() {
///             projectiles.launch(Projectile::new(from.0, aim * 80.0).with_gravity(1.0));
///         }
///     }
/// }
/// # }
/// ```
///
/// - Rules listen for [`ProjectileHit`], which comes on the copy in charge only.
/// - Looks draw something on every [`FlyingProjectile`], and listen for
///   [`ProjectileEnd`].
///
/// A projectile is a point that hits the first collider in its way other than
/// its shooter's. Like [`Shots`], it hits [`Shootable`]s where the shooter saw
/// them. Only the launch and the end are sent, however long it flies. When the
/// shooter is despawned, so is what they have in the air.
#[derive(Component, Default, Clone, PartialEq, Debug)]
#[cfg_attr(feature = "multiplayer", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(not(feature = "multiplayer"), allow(rustdoc::broken_intra_doc_links))]
pub struct Projectiles {
    launched: Vec<Launched>,
    next: u32,
}

#[derive(Clone, Copy, PartialEq, Debug)]
#[cfg_attr(feature = "multiplayer", derive(serde::Serialize, serde::Deserialize))]
struct Launched {
    id: u32,
    /// The tick, once that is over.
    when: Option<u32>,
    projectile: Projectile,
    end: Option<End>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
#[cfg_attr(feature = "multiplayer", derive(serde::Serialize, serde::Deserialize))]
struct End {
    /// Ticks since the launch.
    age: f32,
    /// Which way the surface faces, if it hit one.
    normal: Option<Vector>,
}

impl Projectiles {
    /// Send one on its way.
    pub fn launch(&mut self, projectile: Projectile) {
        self.launched.push(Launched { id: self.next, when: None, projectile, end: None });
        self.next = self.next.wrapping_add(1);
    }

    /// How many are in the air.
    pub fn flying(&self) -> usize {
        self.launched.iter().filter(|l| l.end.is_none()).count()
    }

    /// Whether the copy in charge says something else than this one thought.
    /// Processors differ in the last digits, which isn't worth a correction.
    #[cfg(feature = "multiplayer")]
    fn differ(&self, other: &Self) -> bool {
        let close = |a: Vector, b: Vector| a.distance(b) <= 0.01 + b.length() * 1e-5;
        let same = |(a, b): (&Launched, &Launched)| {
            let ends = match (a.end, b.end) {
                (None, None) => true,
                (Some(a), Some(b)) => (a.age - b.age).abs() < 0.1 && a.normal.is_some() == b.normal.is_some(),
                _ => false,
            };
            (a.id, a.when, a.projectile.kind) == (b.id, b.when, b.projectile.kind)
                && close(a.projectile.from, b.projectile.from)
                && close(a.projectile.velocity, b.projectile.velocity)
                && ends
        };
        self.next != other.next
            || self.launched.len() != other.launched.len()
            || !self.launched.iter().zip(&other.launched).all(same)
    }
}

/// Triggered when a projectile hits something, on the copy in charge. This is
/// where the rules take health away.
#[derive(Event, Clone, Copy, PartialEq, Debug)]
pub struct ProjectileHit {
    /// Who launched it.
    pub shooter: Entity,
    /// The entity with the collider that it hit.
    pub target: Entity,
    /// Where.
    pub at: Vector,
    /// Which way the surface faces.
    pub normal: Vector,
    /// How fast it was at the end.
    pub velocity: Vector,
    /// What was launched.
    pub projectile: Projectile,
}

/// A projectile to draw. Every copy of the game but a dedicated server has one
/// for each that is in the air, moves and turns its `Transform` every frame, and
/// despawns it at the end: insert a sprite or a mesh when it is added. Its
/// front is where +X points in 2D, and where -Z points in 3D. In 2D, the
/// `Transform`'s z is the game's to set.
///
/// It is only for looks. The rules have [`Projectiles`].
#[derive(Component, Clone, Copy, PartialEq, Debug)]
#[require(Transform)]
pub struct FlyingProjectile {
    /// Who launched it.
    pub shooter: Entity,
    /// What was launched.
    pub projectile: Projectile,
}

/// Triggered where [`FlyingProjectile`]s are, when this copy sees one end: for
/// sparks, holes and sounds.
#[derive(Event, Clone, Copy, PartialEq, Debug)]
pub struct ProjectileEnd {
    /// Who launched it.
    pub shooter: Entity,
    /// Where it ended.
    pub at: Vector,
    /// Which way the surface that it hit faces. It hit nothing if there is none.
    pub normal: Option<Vector>,
    /// What was launched.
    pub projectile: Projectile,
}

/// `looks` is whether anyone could be watching.
pub(super) fn plugin(app: &mut App, looks: bool) {
    #[cfg(feature = "multiplayer")]
    {
        use lightyear::prelude::{AppComponentExt, PredictionBuilderExt, PredictionSystems};
        app.component::<Projectiles>().replicate().predict().with_rollback_condition(Projectiles::differ);
        app.configure_sets(FixedPostUpdate, Fly.before(PredictionSystems::UpdateHistory));
    }
    #[cfg(not(feature = "multiplayer"))]
    app.init_resource::<clock::Ticks>()
        .add_systems(FixedFirst, |mut ticks: ResMut<clock::Ticks>| ticks.0 = ticks.0.wrapping_add(1));
    app.add_systems(FixedPostUpdate, fly.in_set(Fly).before(PhysicsSystems::First));
    if looks {
        app.add_systems(PostUpdate, show.after(PhysicsSystems::Writeback).before(TransformSystems::Propagate));
    }
}

/// After the rules, before everything moves.
#[derive(SystemSet, Clone, PartialEq, Eq, Hash, Debug)]
struct Fly;

/// What time it is.
mod clock {
    use bevy::ecs::system::SystemParam;
    #[cfg(feature = "multiplayer")]
    use lightyear::prelude::{InterpolationTimeline, LocalTimeline, NetworkTimeline};

    use super::*;

    #[cfg(not(feature = "multiplayer"))]
    #[derive(Resource, Default)]
    pub struct Ticks(pub u32);

    #[derive(SystemParam)]
    pub struct Clock<'w> {
        fixed: Res<'w, Time<Fixed>>,
        #[cfg(feature = "multiplayer")]
        ticks: Res<'w, LocalTimeline>,
        #[cfg(feature = "multiplayer")]
        others: Res<'w, InterpolationTimeline>,
        #[cfg(not(feature = "multiplayer"))]
        ticks: Res<'w, Ticks>,
    }

    impl Clock<'_> {
        pub fn tick(&self) -> u32 {
            #[cfg(feature = "multiplayer")]
            return self.ticks.tick().0;
            #[cfg(not(feature = "multiplayer"))]
            self.ticks.0
        }

        /// Ticks from `when` to what is on the screen, where others are shown
        /// `late`. The last tick is shown bit by bit until the next one.
        pub fn shown_since(&self, when: u32, late: bool) -> f32 {
            #[cfg(feature = "multiplayer")]
            if late {
                // Here a tick stands for its end, not for its start.
                return self.others.tick().0.wrapping_sub(when) as i32 as f32 + 1.0 + self.others.overstep().to_f32();
            }
            let _ = late;
            self.tick().wrapping_sub(when) as i32 as f32 + self.fixed.overstep_fraction()
        }

        pub fn seconds(&self, ticks: f32) -> f32 {
            ticks * self.fixed.timestep().as_secs_f32()
        }
    }
}
use clock::Clock;

#[cfg(feature = "multiplayer")]
type Ours = Simulated;
#[cfg(not(feature = "multiplayer"))]
type Ours = ();

/// Move everything by a tick, and see what is in the way.
fn fly(
    mut shooters: Query<(Entity, &mut Projectiles), Ours>,
    shots: Shots,
    targets: Query<(), With<Shootable>>,
    clock: Clock,
    gravity: Res<Gravity>,
    #[cfg(feature = "multiplayer")] session: Res<Session>,
    mut commands: Commands,
) {
    #[cfg(feature = "multiplayer")]
    let in_charge = session.in_charge();
    #[cfg(not(feature = "multiplayer"))]
    let in_charge = true;
    let now = clock.tick();
    for (shooter, mut projectiles) in &mut shooters {
        if projectiles.launched.iter().any(|l| l.when.is_none()) {
            // It is sent again anyway, so leave out what is long over.
            projectiles.launched.retain(|l| match (l.when, l.end) {
                (Some(when), Some(end)) => now.wrapping_sub(when) < end.age as u32 + KEEP,
                _ => true,
            });
            for launched in &mut projectiles.launched {
                launched.when.get_or_insert(now);
            }
        }
        for i in 0..projectiles.launched.len() {
            let Launched { when: Some(when), projectile, end: None, .. } = projectiles.launched[i] else { continue };
            let age = now.wrapping_sub(when) as i32 as f32;
            if age < 0.0 {
                continue;
            }
            let last = projectile.lifetime / clock.seconds(1.0);
            let next = (age + 1.0).min(last);
            let place = |age| projectile.at(gravity.0, clock.seconds(age));
            // Whether someone was hit is up to the copy in charge, which knows
            // best where they were. Until it says so, `show` pretends.
            let passes = |entity| !in_charge && targets.contains(entity);
            let hit = point_along(place(age), place(next)).and_then(|(towards, length)| {
                shots
                    .cast(shooter, place(age), towards, length, &SpatialQueryFilter::default(), &passes)
                    .map(|h| (h, length))
            });
            let end = match hit {
                Some((hit, length)) => {
                    let age = age + (next - age) * hit.distance / length;
                    if in_charge {
                        commands.trigger(ProjectileHit {
                            shooter,
                            target: hit.entity,
                            at: place(age),
                            normal: hit.normal,
                            velocity: projectile.velocity_at(gravity.0, clock.seconds(age)),
                            projectile,
                        });
                    }
                    End { age, normal: Some(hit.normal) }
                }
                None if next >= last => End { age: last.max(0.0), normal: None },
                None => continue,
            };
            projectiles.launched[i].end = Some(end);
        }
    }
}

/// What this copy draws for one.
struct Drawn {
    /// Nothing after it ended.
    entity: Option<Entity>,
    /// Where it was in the last frame.
    at: Vector,
}

/// Keep one [`FlyingProjectile`] for each that is in the air.
fn show(
    shooters: Query<(Entity, &Projectiles, Has<Late>)>,
    mut drawn: Local<HashMap<(Entity, u32, Option<u32>), Drawn>>,
    mut listed: Local<HashSet<(Entity, u32, Option<u32>)>>,
    mut places: Query<&mut Transform, With<FlyingProjectile>>,
    space: SpatialQuery,
    targets: Query<(), With<Shootable>>,
    clock: Clock,
    gravity: Res<Gravity>,
    #[cfg(feature = "multiplayer")] session: Res<Session>,
    mut commands: Commands,
) {
    listed.clear();
    #[cfg(feature = "multiplayer")]
    let guess = !session.in_charge();
    #[cfg(not(feature = "multiplayer"))]
    let guess = false;
    for (shooter, projectiles, late) in &shooters {
        for launched in &projectiles.launched {
            let Some(when) = launched.when else { continue };
            let age = clock.shown_since(when, late);
            if age < 0.0 {
                continue;
            }
            let projectile = launched.projectile;
            let key = (shooter, launched.id, launched.when);
            listed.insert(key);
            let mut end = launched
                .end
                .filter(|end| end.age <= age)
                .map(|end| (projectile.at(gravity.0, clock.seconds(end.age)), end.normal, age - end.age < NEWS));
            let at = projectile.at(gravity.0, clock.seconds(age));
            let known = drawn.get(&key);
            if known.is_some_and(|known| known.entity.is_none()) {
                continue;
            }
            // Don't let the player wait for the copy in charge to see their own hits.
            if guess && !late && end.is_none() {
                let from = known.map_or(projectile.from, |known| known.at);
                end = point_along(from, at).and_then(|(towards, length)| {
                    let hits = |entity| entity != shooter && targets.contains(entity);
                    let hit = space.cast_ray_predicate(from, towards, length, true, &default(), &hits)?;
                    Some((from + *towards * hit.distance, Some(hit.normal), true))
                });
            }
            let entity = known.and_then(|known| known.entity);
            if let Some((at, normal, news)) = end {
                if let Some(entity) = entity {
                    commands.entity(entity).try_despawn();
                }
                // One that was in the air here always shows how it ended.
                if news || entity.is_some() {
                    commands.trigger(ProjectileEnd { shooter, at, normal, projectile });
                }
                drawn.insert(key, Drawn { entity: None, at });
                continue;
            }
            let velocity = projectile.velocity_at(gravity.0, clock.seconds(age));
            let entity = match entity {
                Some(entity) => {
                    if let Ok(mut transform) = places.get_mut(entity) {
                        super::super::face(&mut transform, at, velocity);
                    }
                    entity
                }
                None => {
                    let mut transform = Transform::default();
                    super::super::face(&mut transform, at, velocity);
                    commands.spawn((FlyingProjectile { shooter, projectile }, transform)).id()
                }
            };
            drawn.insert(key, Drawn { entity: Some(entity), at });
        }
    }
    // The shooter is gone, or the copy in charge says that it never was.
    drawn.retain(|key, gone| {
        let keep = listed.contains(key);
        if !keep && let Some(entity) = gone.entity {
            commands.entity(entity).try_despawn();
        }
        keep
    });
}

/// On what this copy shows a little in the past.
#[cfg(feature = "multiplayer")]
use lightyear::prelude::Interpolated as Late;
/// Nothing is, without multiplayer.
#[cfg(not(feature = "multiplayer"))]
#[derive(Component)]
struct Late;
