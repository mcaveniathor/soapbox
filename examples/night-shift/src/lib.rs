//! Night Shift. The host builds the floor, validates actions and tracks the haul.
//! Every player predicts their own movement against the same walls.

#![doc = include_str!("../README.md")]

mod crew;
pub use crew::{Accessory, Loadout, Role, SUPPORT_RANGE, in_support_range};
mod combat;
pub use combat::{AIM, FIRE_INTERVAL, Gear, Guard, RECOVERY, RELOAD, SPARES, rescue, target};
mod security;
use security::{Disturbance, Steps};
pub use security::{Sensor, Signal, Walls, Watch};
use serde::{Deserialize, Serialize};
use soapbox::prelude::*;

/// A solo job or a crew of up to four.
pub fn game() -> Game {
    Game::new("night_shift", "Night Shift", env!("CARGO_PKG_VERSION"))
        .online_version(concat!(env!("CARGO_PKG_VERSION"), "-night-shift-5"))
        .max_players(4)
}

/// The van is always in the west loading bay.
pub const BAY: IVec2 = IVec2::new(-2, 0);
/// Room spacing in world units.
pub const SIZE: Vec2 = Vec2::new(84., 62.);
/// Clear width of an open doorway.
pub const WIDTH: f32 = 26.;
/// Wall thickness.
pub const WALL: f32 = 6.;
const GRID: RoomGrid = RoomGrid::new(SIZE, WALL, WIDTH).unwrap();
const RADIUS: f32 = 5.;
const REACH: f32 = 17.;

/// World position of the middle of a room.
pub fn center(room: IVec2) -> Vec2 {
    GRID.center(room)
}

/// Room containing a world position.
pub fn room_at(at: Vec2) -> IVec2 {
    GRID.cell_at(at)
}

/// The immutable part of the job, sent once to each arrival.
#[derive(Component, Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Floor {
    /// Seed for replaying this job.
    pub seed: u64,
    /// Connected rooms and doors.
    pub map: RoomLayout,
    /// Security office holding the keycard.
    pub office: IVec2,
    /// Destination behind the security doors.
    pub vault: IVec2,
}

impl Floor {
    /// Grow twelve rooms and place a vault at maximum walking distance.
    pub fn generate(seed: u64) -> Self {
        let mut rng = Rng::new(seed);
        let map = RoomLayout::grow(BAY, 12, 2, |p| p.x.abs() <= 2 && p.y.abs() <= 1, &mut rng)
            .expect("the footprint has fifteen connected cells");
        let distances = routes_from(BAY, |room| map.neighbors(room));
        let vault = map.rooms().iter().copied().max_by_key(|&r| distances.distance_to(r)).unwrap();
        // A farthest room cannot be on a shortest path to any other room.
        let offices: Vec<_> =
            map.rooms().iter().copied().filter(|&r| r != vault && distances.distance_to(r).unwrap() >= 2).collect();
        let office = *rng.pick(&offices);
        Self { seed, map, office, vault }
    }

    /// Doors that accept the crew's keycard.
    pub fn locks(&self) -> impl Iterator<Item = Vec2> + '_ {
        self.map.neighbors(self.vault).map(|r| center(r).midpoint(center(self.vault)))
    }

    /// Shortest routes through the doors currently open.
    pub fn routes(&self, from: IVec2, stage: Stage) -> Routes<IVec2> {
        routes_from(from, |room| self.exits(room, stage))
    }

    fn unlocked(&self, door: [IVec2; 2], stage: Stage) -> bool {
        stage == Stage::Open || !door.contains(&self.vault)
    }

    fn exits(&self, room: IVec2, stage: Stage) -> impl Iterator<Item = IVec2> + '_ {
        self.map.neighbors(room).filter(move |&next| self.unlocked([room, next], stage))
    }

    fn walkable(&self, at: Vec2, stage: Stage) -> bool {
        GRID.can_stand(&self.map, at, RADIUS, |door| self.unlocked(door, stage))
    }
}

/// Security access shared by everyone, even if the card finder leaves.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug, Default)]
pub enum Stage {
    /// Search the office.
    #[default]
    Search,
    /// Use the card at any vault door.
    Card,
    /// All vault doors are open.
    Open,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
enum Approach {
    Quiet,
    Loud,
}
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
struct Contract(Quest<Approach>);
impl Default for Contract {
    fn default() -> Self {
        Self(Quest::Active(Approach::Quiet))
    }
}

// Resolve after detection and hits so a wipe forfeits even the quiet bonus.
fn settle(mut job: Single<&mut Job>) {
    let (failed, complete, alarm) = (job.failed, job.complete(), job.alarmed);
    let mut contract = job.contract;
    let bonus = contract.0.advance(|step| match step {
        _ if failed => Decision::Fail,
        Approach::Quiet if complete && !alarm => Decision::Award(5000),
        _ if complete => Decision::Award(0),
        Approach::Quiet if alarm => Decision::Next(Approach::Loud),
        _ => Decision::Wait,
    });
    if contract != job.contract {
        job.contract = contract;
    }
    if let Some(n) = bonus {
        job.bonus = n
    }
}

/// Mutable progress for this job.
#[derive(Component, Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
pub struct Job {
    contract: Contract,
    bonus: u32,
    /// Crew access to the vault.
    pub stage: Stage,
    /// The crew has lost its quiet-job bonus.
    pub alarmed: bool,
    /// All crew members are down and the job is over.
    pub failed: bool,
    /// Time spent together in the van after loading both bags.
    pub extraction: Extraction,
    /// Which bags are safely in the van.
    pub stowed: [bool; 2],
}

impl Job {
    /// Dollars secured at extraction, including the bonus for avoiding detection.
    pub fn payout(&self) -> u32 {
        if self.failed {
            return 0;
        }
        self.stowed.iter().filter(|&&bag| bag).count() as u32 * 10_000 + self.bonus
    }

    /// A successful delivery or a crew wipe ends play.
    pub fn finished(&self) -> bool {
        self.failed || self.complete()
    }

    /// The crew has escaped with both bags.
    pub fn complete(&self) -> bool {
        self.extraction.escaped
    }

    /// Use the same reach and priority checks for prompts and authoritative actions.
    pub fn action<'a>(
        &self,
        floor: &Floor,
        runner: &Runner,
        bags: impl Iterator<Item = (Entity, &'a Bag, &'a Item)>,
    ) -> Option<InteractionChoice<Task>> {
        let mut choices = Interactions::new(runner.at, REACH);
        match self.stage {
            Stage::Search => {
                choices.offer(center(floor.office), 0, Task::Keycard, "Take keycard");
                for lock in floor.locks() {
                    choices.blocked(lock, 1, "Requires keycard");
                }
            }
            Stage::Card => {
                for lock in floor.locks() {
                    choices.offer(lock, 0, Task::Unlock, "Open vault");
                }
            }
            Stage::Open => {
                for (id, bag, item) in bags {
                    if self.stowed[bag.number] {
                        continue;
                    }
                    if item.in_hands_of() == Some(runner.slot) {
                        let mut delivery = Interactions::new(runner.at, REACH);
                        delivery.offer(center(BAY), 0, Task::Deliver(bag.number), "Load van");
                        return delivery.finish();
                    }
                    if item.held.is_none() && room_at(runner.at) == room_at(bag.at) {
                        choices.offer(bag.at, bag.number, Task::Collect(id), "Take bag");
                    }
                }
            }
        }
        choices.finish()
    }
}

/// Locally resolved target. Only button presses travel over the network.
#[derive(Clone, Copy)]
pub enum Task {
    /// Share access with the crew.
    Keycard,
    /// Open the vault.
    Unlock,
    /// Pick up this bag.
    Collect(Entity),
    /// Secure this bag in the van.
    Deliver(usize),
}

/// A bag left in the world when its carrier disconnects.
#[derive(Component, Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Bag {
    /// Stable index into the van's cargo.
    pub number: usize,
    /// Last position on the ground.
    pub at: Vec2,
}

/// One member of the crew.
#[derive(Component, Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
pub struct Runner {
    /// Whether this tick's predicted movement is blocked by a knockdown.
    pub down: bool,
    /// Also the carrier number.
    pub slot: usize,
    /// Position in world units.
    pub at: Vec2,
}

player_owned!(Runner, slot);

impl Ease for Runner {
    fn interpolating_curve_unbounded(from: Self, to: Self) -> impl Curve<Self> {
        FunctionCurve::new(Interval::EVERYWHERE, move |t| Runner { at: from.at.lerp(to.at, t), ..to.clone() })
    }
}

/// Requested movement direction.
#[derive(Serialize, Deserialize, Reflect, Clone, PartialEq, Debug, Default, MapEntities)]
pub struct Walk(pub Vec2);

movement_input!(Walk, 0, Vec2);

/// One press from a player.
#[derive(Clone, Copy, Serialize, Deserialize, Debug)]
pub enum Order {
    /// Operate the nearest target, or confirm the result as host.
    Use,
    /// Leave a bag for someone else.
    Drop,
    /// Draw guards toward this player with a whistle.
    Whistle,
    /// Shoot the nearest exposed guard.
    Fire,
    /// Refill the sidearm early.
    Reload,
    /// Cycle roles before leaving the bay.
    NextRole,
    /// Cycle equipment before leaving the bay.
    NextAccessory,
    /// Activate the current role's support ability.
    Support,
}

/// Install the same fixed-tick rules for solo, host, guests and tests.
pub fn rules(app: &mut App) {
    replicate!(app; Floor, Job, Bag, Watch, Guard, Gear, Loadout, Runner => predict());
    app.linear_interpolate::<Runner>()
        .add_player_input::<Walk>()
        .add_player_message::<Order>()
        .add_cue::<Signal>()
        .add_message::<Disturbance>()
        .add_message::<combat::Strike>()
        .add_observer(enter)
        .add_systems(OnEnter(Screen::Playing), setup.run_if(in_charge))
        .add_systems(
            FixedUpdate,
            (
                walk,
                (crew::support, security::footsteps, combat::weapons, interact, security::scan, combat::hits, settle)
                    .chain()
                    .run_if(in_charge),
            )
                .chain()
                .run_if(in_state(Screen::Playing)),
        );
}

fn enter(enters: On<PlayerEnters>, mut commands: Commands) {
    let slot = enters.player.slot;
    let at = center(BAY) + [Vec2::ZERO, Vec2::X, Vec2::NEG_Y, Vec2::Y][slot] * 16.;
    commands.spawn_for_player(
        &enters.player,
        (
            Runner { slot, at, down: false },
            Steps::new(at),
            Gear::default(),
            Loadout::new(slot),
            Carrier { number: slot, places: 1 },
        ),
    );
}

fn setup(seed: Res<Seed>, mut next: Local<Option<Rng>>, mut commands: Commands) {
    let seed = match next.as_mut() {
        Some(rng) if !seed.is_changed() => rng.next_u64(),
        _ => {
            *next = Some(Rng::new(seed.0));
            seed.0
        }
    };
    let floor = Floor::generate(seed);
    let shared = || Replicate::to_clients(NetworkTarget::All);
    for (number, dx) in [-10., 10.].into_iter().enumerate() {
        let bag = Bag { number, at: center(floor.vault) + Vec2::X * dx };
        commands.spawn_playing((bag, Item { bulky: true, ..default() }, shared()));
    }
    security::spawn(&floor, &mut commands);
    commands.spawn_playing((floor, Job::default(), shared()));
}

fn walk(
    mut runners: Query<(&mut Runner, &ActionState<Walk>), Simulated>,
    floor: Single<(&Floor, &Job)>,
    time: Res<Time>,
) {
    let (floor, job) = *floor;
    if job.finished() {
        return;
    }
    for (mut player, input) in &mut runners {
        if player.down {
            continue;
        }
        let delta = input.0.displacement(64., time.delta_secs());
        for step in [Vec2::X * delta.x, Vec2::Y * delta.y] {
            let at = player.at + step;
            if floor.walkable(at, job.stage) {
                player.at = at;
            }
        }
    }
}

fn interact(
    mut orders: MessageReader<FromPlayer<Order>>,
    players: Query<&Player>,
    runners: Query<(Entity, &Runner)>,
    mut steps: Query<&mut Steps>,
    mut gear: Query<&mut Gear>,
    mut sounds: MessageWriter<Disturbance>,
    mut floor: Single<(&Floor, &mut Job)>,
    mut bags: ParamSet<(Query<(Entity, &Bag, &Item)>, Items, Query<&mut Bag>)>,
    session: Res<Session>,
    mut commands: Commands,
) {
    let (floor, job) = &mut *floor;
    let finished = job.finished();
    let mut confirmed = false;
    for order in orders.read() {
        let Ok(player) = players.get(order.player) else { continue };
        let Some((actor, runner)) = find_owned(player, runners) else { continue };
        if job.finished() {
            confirmed |= finished && player.host && matches!(order.message, Order::Use);
            continue;
        }
        if !matches!(order.message, Order::Use | Order::Whistle | Order::Drop)
            || !gear.get(actor).is_ok_and(|kit| !kit.health.is_dead())
        {
            continue;
        }
        if matches!(order.message, Order::Whistle) {
            if let Ok(mut step) = steps.get_mut(actor)
                && step.cooldown == 0
            {
                sounds.write(Disturbance::new(runner, 145.));
                step.cooldown = 64;
            }
            continue;
        }
        if matches!(order.message, Order::Drop) {
            if let Some(id) = bags.p1().put_down(player.slot) {
                bags.p2().get_mut(id).unwrap().at = runner.at;
                sounds.write(Disturbance::new(runner, 82.));
            }
            continue;
        }
        let crew = runners.iter().filter_map(|(id, r)| Some((id, r, gear.get(id).ok()?)));
        if let Some(id) = rescue(runner.at, &floor.walls(job.stage), crew) {
            let slot = runners.get(id).unwrap().1.slot;
            let mut kit = gear.get_mut(actor).unwrap();
            if kit.revive.is_none_or(|c| *c.target() != slot) {
                kit.revive = Some(Channel::new(slot, 32));
            }
            continue;
        }
        let choice = job.action(floor, runner, bags.p0().iter());
        match choice.and_then(InteractionChoice::into_action) {
            Some(Task::Keycard) => job.stage = Stage::Card,
            Some(Task::Unlock) => {
                job.stage = Stage::Open;
                sounds.write(Disturbance::new(runner, 100.));
            }
            Some(Task::Collect(id)) => {
                bags.p1().take(player.slot, id);
            }
            Some(Task::Deliver(number)) => {
                if let Some(id) = bags.p1().put_down(player.slot) {
                    job.stowed[number] = true;
                    commands.entity(id).despawn();
                }
            }
            None => {}
        }
    }
    for (actor, runner) in &runners {
        let Ok(kit) = gear.get(actor) else { continue };
        let Some(channel) = kit.revive else { continue };
        let mut active = Some(channel);
        let target = channel.target();
        let other = runners.iter().find(|(_, r)| r.slot == *target);
        let valid = !job.finished()
            && !kit.health.is_dead()
            && other.is_some_and(|(id, r)| {
                gear.get(id).is_ok_and(|k| k.health.is_dead())
                    && r.at.distance(runner.at) <= REACH
                    && floor.walls(job.stage).clear(runner.at, r.at)
            });
        let done = Channel::advance(&mut active, |_| valid);
        gear.get_mut(actor).unwrap().revive = active;
        if done.is_some()
            && let Some((id, r)) = other
            && gear.get_mut(id).unwrap().health.revive(2)
        {
            commands.play_cue(id, Signal::Revived(r.at));
        }
    }
    if !job.finished() && job.stowed == [true; 2] {
        let present = runners.iter().filter(|(_, r)| room_at(r.at) == BAY).count();
        job.extraction.advance(present, runners.iter().count(), true, false, 64);
    }
    // Consume the whole batch and queue at most one transition.
    if confirmed {
        if *session == Session::Local {
            commands.leave_match();
        } else {
            commands.end_match();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_doors_fit_a_runner_but_jambs_and_locked_doors_block_them() {
        for seed in 1..=32 {
            let floor = Floor::generate(seed);
            for &[a, b] in floor.map.doors() {
                let midpoint = center(a).midpoint(center(b));
                let across = (a - b).as_vec2().perp();
                assert!(floor.walkable(midpoint + across * 8., Stage::Open));
                assert!(!floor.walkable(midpoint + across * 9., Stage::Open));
                for side in [a, b] {
                    let at = midpoint + (center(side) - midpoint).normalize();
                    assert_eq!(floor.walkable(at, Stage::Card), ![a, b].contains(&floor.vault));
                }
            }
        }
    }
}
