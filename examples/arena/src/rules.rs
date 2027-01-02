//! Who moves where, who hits whom, and who wins.

mod support;
pub use support::{CLINIC, CLINIC_HALF, Shield, Supplies};
use support::{Clinic, open_crate, recover};

use serde::{Deserialize, Serialize};
use soapbox::prelude::*;

/// Half the size of the arena.
pub const ARENA: Vec2 = Vec2::new(700.0, 450.0);
pub const RADIUS: f32 = 18.0;
pub(crate) const SPEED: f32 = 260.0;
/// How far a shot flies in a second.
pub const SHOT_SPEED: f32 = 900.0;
const HEALTH: u8 = 4;
/// A shot followed by 16 ticks without one.
const SIDEARM_DELAY: u32 = 17;
const CARBINE_DELAY: u32 = 6;
const RELOAD: u32 = 64;
const MAGAZINE: u8 = 12;
const POINTS_TO_WIN: u32 = 10;
/// Ticks between winning and what comes after.
const CELEBRATE: u32 = 64 * 5;

/// The walls inside the arena: middle and half size.
pub const WALLS: [(Vec2, Vec2); 6] = [
    (Vec2::new(0.0, 170.0), Vec2::new(130.0, 14.0)),
    (Vec2::new(0.0, -170.0), Vec2::new(130.0, 14.0)),
    (Vec2::new(-330.0, 0.0), Vec2::new(14.0, 120.0)),
    (Vec2::new(330.0, 0.0), Vec2::new(14.0, 120.0)),
    (Vec2::new(-480.0, 260.0), Vec2::new(60.0, 60.0)),
    (Vec2::new(480.0, -260.0), Vec2::new(60.0, 60.0)),
];

/// What a player moves.
#[derive(Component, Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Fighter {
    /// The [`Player::slot`] it belongs to.
    pub slot: usize,
    pub name: String,
}

#[derive(Component, Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
pub struct Health(pub u8);

#[derive(Component, Serialize, Deserialize, Clone, Copy, PartialEq, Debug, Default)]
pub struct Points(pub u32);

player_owned!(Fighter, slot);

/// Carry the relevant part of a query through a nearest-fighter search.
pub(crate) struct FighterTarget<T> {
    slot: usize,
    pub at: Vec2,
    pub data: T,
}

impl Fighter {
    pub(crate) fn target<T>(&self, at: &Position, data: T) -> FighterTarget<T> {
        FighterTarget { slot: self.slot, at: at.0, data }
    }
}

impl<T> Targetable for FighterTarget<T> {
    type Position = Vec2;
    type Key = usize;

    fn target_position(&self) -> Vec2 {
        self.at
    }

    fn target_key(&self) -> usize {
        self.slot
    }
}

impl Scored for Points {
    type Score = u32;

    fn score(&self) -> u32 {
        self.0
    }
}

impl HasHealth for Health {
    fn health_fraction(&self) -> f32 {
        f32::from(self.0) / f32::from(HEALTH)
    }
}

impl Damageable for Health {
    type Damage = u8;

    fn apply_damage(&mut self, hit: u8) -> Option<u8> {
        let excess = hit.saturating_sub(self.0);
        self.0 = self.0.saturating_sub(hit);
        (excess > 0).then_some(excess)
    }
}

/// The starter pistol recharges itself. The carbine needs a fresh magazine.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug, Default)]
pub enum Weapon {
    #[default]
    Sidearm,
    Carbine {
        rounds: u8,
        reload_ticks: u32,
    },
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Slot {
    Hand,
    Sling,
}

impl Equippable for Weapon {
    type Slot = Slot;
    fn compatible_with(&self, slot: &Slot) -> bool {
        // A reload must be cancelled before the weapon can be stowed.
        *slot == Slot::Hand || !matches!(self, Self::Carbine { reload_ticks: 1.., .. })
    }
}

/// The hand always holds a weapon. The sling holds the spare, magazine included.
#[derive(Component, Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
pub struct Gun {
    slots: [(Slot, Option<Weapon>); 2],
    fire_delay: u8,
    pub shots: u32,
    switching: bool,
}

impl Default for Gun {
    fn default() -> Self {
        Self {
            slots: [(Slot::Hand, Some(Weapon::Sidearm)), (Slot::Sling, None)],
            fire_delay: 0,
            shots: 0,
            switching: false,
        }
    }
}

impl Gun {
    pub fn weapon(&self) -> Weapon {
        self.slots[0].1.unwrap()
    }

    fn in_hand(&mut self) -> &mut Weapon {
        self.slots[0].1.as_mut().unwrap()
    }

    pub fn spare(&self) -> Option<Weapon> {
        self.slots[1].1
    }

    pub fn reloading(&self) -> bool {
        self.action().is_some()
    }

    fn take_carbine(&mut self, rounds: u8) {
        let mut gear = Equipment::new(&mut self.slots).unwrap();
        if gear.equip(Weapon::Carbine { rounds, reload_ticks: 0 }, Slot::Sling).is_ok() {
            self.switch();
        }
    }

    fn switch(&mut self) {
        if self.spare().is_none() {
            return;
        }
        // The independent firing delay continues even across a cancelled reload.
        cancel_action(self);
        Equipment::new(&mut self.slots).unwrap().swap(Slot::Hand, Slot::Sling);
    }

    fn drop_carbine(&mut self) -> Option<u8> {
        if self.weapon() != Weapon::Sidearm {
            self.switch();
        }
        match Equipment::new(&mut self.slots).unwrap().unequip(Slot::Sling)? {
            Weapon::Carbine { rounds, .. } => Some(rounds),
            Weapon::Sidearm => unreachable!(),
        }
    }

    fn reset(&mut self) {
        *self = Self { shots: self.shots, ..default() };
    }
}

impl HasCooldown for Gun {
    fn remaining(&self) -> u32 {
        self.fire_delay.into()
    }

    fn set_remaining(&mut self, ticks: u32) {
        self.fire_delay = u8::try_from(ticks).unwrap_or(u8::MAX);
    }

    fn duration(&self) -> u32 {
        match self.weapon() {
            Weapon::Sidearm => SIDEARM_DELAY,
            Weapon::Carbine { .. } => CARBINE_DELAY,
        }
    }
}

/// Only a carbine with room in the magazine can start this action.
pub struct ReloadMagazine;

impl TimedAction for Gun {
    type Action = ReloadMagazine;

    fn action(&self) -> Option<(ReloadMagazine, u32)> {
        match self.weapon() {
            Weapon::Carbine { reload_ticks, .. } if reload_ticks > 0 => Some((ReloadMagazine, reload_ticks)),
            _ => None,
        }
    }

    fn action_duration(&self, _: &ReloadMagazine) -> u32 {
        match self.weapon() {
            Weapon::Carbine { rounds, .. } if rounds < MAGAZINE => RELOAD,
            _ => 0,
        }
    }

    fn set_action(&mut self, action: Option<(ReloadMagazine, u32)>) {
        if let Weapon::Carbine { reload_ticks, .. } = self.in_hand() {
            *reload_ticks = action.map_or(0, |(_, ticks)| ticks);
        }
    }
}

impl HasProgress for Gun {
    fn progress(&self) -> f32 {
        if self.reloading() {
            action_progress(self)
        } else if self.is_empty() && self.weapon() != Weapon::Sidearm {
            0.
        } else {
            self.cooldown_progress()
        }
    }
}

impl HasCharges for Gun {
    fn charges(&self) -> u32 {
        match self.weapon() {
            Weapon::Sidearm => self.ready().into(),
            Weapon::Carbine { rounds, .. } => rounds.into(),
        }
    }

    fn capacity(&self) -> u32 {
        match self.weapon() {
            Weapon::Sidearm => 1,
            Weapon::Carbine { .. } => MAGAZINE.into(),
        }
    }

    fn set_charges(&mut self, charges: u32) {
        match self.in_hand() {
            Weapon::Sidearm if charges == 0 => self.restart(),
            Weapon::Sidearm => self.set_remaining(0),
            Weapon::Carbine { rounds, .. } => *rounds = charges.min(MAGAZINE.into()) as u8,
        }
    }
}

/// A boost lasts four seconds. Another one refreshes the timer.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
pub struct Speed(pub u32);

lifetime!(Speed, 0);

/// Movement bonuses affect speed before the input is applied.
#[derive(PartialEq, Eq)]
pub struct MoveSpeed;

impl StatModifier for Speed {
    type Stat = MoveSpeed;

    fn stat(&self) -> MoveSpeed {
        MoveSpeed
    }

    fn modifier(&self) -> Modifier {
        Modifier::Percent(50.)
    }
}

impl StatusEffect for Speed {
    type Kind = ();
    fn kind(&self) {}
    fn stacking(&self) -> Stacking {
        Stacking::Refresh
    }
}

#[derive(Component, Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
pub struct Boosts(pub Vec<Speed>);

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
pub enum PickupKind {
    Crate,
    Rack,
    Speed,
    Dropped { rounds: u8, owner: Option<usize> },
}

// Limit loose weapons even in a long game without a winner. Only the host
// needs this timer because despawning the pickup replicates to everyone.
#[derive(Component)]
struct DiscardAfter(u32);

lifetime!(DiscardAfter, 0);

/// Pads restock. A dropped carbine can be picked up once.
#[derive(Component, Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
pub struct Pickup {
    pub kind: PickupKind,
    pub at: Vec2,
    wait: u32,
}

cooldown!(Pickup, wait, 64 * 8);

/// Someone fired. A [`Cue`] by their fighter.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
pub struct Shot {
    /// The end of the gun.
    pub from: Vec2,
    /// Which way, with a length of 1.
    pub towards: Vec2,
}

/// Someone was hit. A [`Cue`] by their fighter, which only the copy in charge plays.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
pub struct Struck {
    pub at: Vec2,
    /// Whether that was their last bit of health.
    pub down: bool,
    /// A shield stopped the projectile.
    pub absorbed: bool,
}

/// Choose on the host before the round starts.
#[derive(Resource, Serialize, Deserialize, Clone, Copy, PartialEq, Debug, Default)]
pub enum Mode {
    #[default]
    Skirmish,
    Domination,
    Survival,
}
/// Square half-width of the central control point.
pub const POINT: f32 = 80.;
/// Half-width of a telegraphed strike.
pub const BLAST: f32 = 72.;

fn objectives(
    mut rounds: Query<&mut Round>,
    mut fighters: Query<(Entity, &Fighter, &Position, &mut Points, &mut Health)>,
    mut commands: Commands,
) {
    let Ok(mut round) = rounds.single_mut() else { return };
    if round.phase != RoundPhase::Playing || fighters.is_empty() {
        return;
    }
    match round.mode {
        Mode::Skirmish => {}
        Mode::Domination => {
            let inside = |p: Vec2| p.abs().max_element() <= POINT;
            let sides = fighters.iter().filter(|(_, _, p, _, _)| inside(p.0)).map(|(_, f, _, _, _)| (f.slot, 1));
            round.point.advance(sides, 96, 1);
            let owner = round.point.owner;
            if let Some((_, _, _, mut points, _)) = fighters
                .iter_mut()
                .find(|(_, f, p, _, _)| Some(f.slot) == owner && inside(p.0) && !round.point.contested)
            {
                round.hold += 1;
                if round.hold == 64 {
                    points.0 += 1;
                    round.hold = 0;
                }
            } else {
                round.hold = 0;
            }
        }
        Mode::Survival => {
            let alive = round.strikes.len();
            if let Some(budget) = round.waves.advance(&[1, 2, 3, 4, 5, 6], alive, 64) {
                round.warning = 64;
                for (_, _, p, _, _) in &fighters {
                    for n in 0..budget {
                        let offset = if n == 0 { Vec2::ZERO } else { Vec2::from_angle(n as f32 * 2.4) * 145. };
                        round.strikes.push(p.0 + offset);
                    }
                }
            } else if round.warning > 0 {
                round.warning -= 1;
                if round.warning == 0 {
                    let mut lost = false;
                    for (id, _, p, _, mut health) in &mut fighters {
                        if round.strikes.iter().any(|at| (*at - p.0).abs().max_element() <= BLAST) {
                            let down = damage(&mut *health, 1).killed;
                            commands.play_cue(id, Struck { at: p.0, down, absorbed: false });
                            lost |= down;
                        }
                    }
                    round.strikes.clear();
                    if lost {
                        round.winner = Some("Barrage".into());
                    }
                }
            } else if round.waves.finished {
                round.winner = Some("Squad".into());
            }
        }
    }
}

/// How the round stands. There is one on every copy.
#[derive(Component, Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Round {
    pub mode: Mode,
    pub point: CapturePoint<usize>,
    hold: u32,
    pub strikes: Vec<Vec2>,
    pub warning: u32,
    pub waves: Encounter,
    pub winner: Option<String>,
    pub phase: RoundPhase,
}

impl Default for Round {
    fn default() -> Self {
        Self {
            winner: None,
            phase: RoundPhase::Playing,
            mode: default(),
            point: default(),
            hold: 0,
            strikes: vec![],
            warning: 0,
            waves: default(),
        }
    }
}

enum NextRound {
    Lobby,
    Restart,
}

struct ArenaRules {
    won: bool,
    hosting: bool,
}

impl RoundRules for ArenaRules {
    type Next = NextRound;

    fn finished(&self) -> bool {
        self.won
    }

    fn celebration_ticks(&self) -> u32 {
        CELEBRATE
    }

    fn after_round(&self) -> Option<NextRound> {
        Some(if self.hosting { NextRound::Lobby } else { NextRound::Restart })
    }
}

/// What a player presses in one tick.
#[derive(Serialize, Deserialize, Reflect, Clone, PartialEq, Debug, Default, MapEntities)]
pub struct Steer {
    pub go: Vec2,
    /// Which way to look, in radians.
    pub aim: f32,
    pub fire: bool,
    /// Press once to replace a partly used or empty magazine.
    pub reload: bool,
    pub switch: bool,
    pub drop_carbine: bool,
}

movement_input!(Steer, go, Vec2);

/// Someone went down.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Down {
    pub who: String,
    pub by: String,
}

/// Written on the copy in charge when a round has been won.
#[derive(Message, Clone, Debug)]
pub struct RoundOver {
    /// Everyone's [`Player::slot`] and points, best first.
    pub standings: Vec<(usize, u32)>,
}

pub fn plugin(app: &mut App) {
    if !app.world().contains_resource::<Mode>() {
        app.insert_resource(match std::env::var("ARENA_MODE").as_deref() {
            Ok("domination") => Mode::Domination,
            Ok("survival") => Mode::Survival,
            _ => Mode::Skirmish,
        });
    }
    replicate!(app; Fighter, Health, Shield, Points, Round, Pickup, Gun => predict(), Boosts => predict());
    cues!(app; Shot, Struck, Supplies);
    app.add_player_input::<Steer>()
        .add_server_message::<Down>()
        .add_message::<RoundOver>()
        .insert_resource(Gravity(Vec2::ZERO))
        .add_observer(give_fighter)
        .add_observer(start_over)
        .add_observer(hurt)
        .add_systems(OnEnter(Screen::Playing), (build_walls, start_round.run_if(in_charge)))
        .add_systems(PreUpdate, give_body)
        .add_systems(
            FixedUpdate,
            (
                walk,
                tick_cooldowns_filtered::<Gun, Simulated>,
                (
                    recover,
                    tick_lifetimes::<DiscardAfter>,
                    despawn_expired::<DiscardAfter>,
                    tick_cooldowns::<Pickup>,
                    take_pickups,
                    drop_carbine,
                )
                    .chain()
                    .run_if(in_charge),
                shoot,
                objectives.run_if(in_charge),
                finish_round.run_if(in_charge),
            )
                .chain(),
        );
}

fn build_walls(mut commands: Commands) {
    let edge = 20.0;
    let (w, h) = (ARENA.x + edge, ARENA.y + edge);
    let edges = [
        (Vec2::new(0.0, h), Vec2::new(w + edge, edge)),
        (Vec2::new(0.0, -h), Vec2::new(w + edge, edge)),
        (Vec2::new(w, 0.0), Vec2::new(edge, h + edge)),
        (Vec2::new(-w, 0.0), Vec2::new(edge, h + edge)),
    ];
    for (middle, half) in WALLS.into_iter().chain(edges) {
        commands.spawn_playing((
            Wall(half),
            RigidBody::Static,
            Collider::rectangle(half.x * 2.0, half.y * 2.0),
            Position(middle),
            Rotation::default(),
        ));
    }
}

/// Half its size.
#[derive(Component)]
pub struct Wall(pub Vec2);

fn start_round(mut commands: Commands, mode: Res<Mode>, ranked: Option<Res<RankedMatch>>) {
    let mode = if ranked.is_some() { Mode::Skirmish } else { *mode };
    commands.spawn_playing((Round { mode, ..default() }, Replicate::to_clients(NetworkTarget::All)));
    commands.spawn_playing(Clinic::default());
    for (at, kind) in [
        (Vec2::new(-480., 0.), PickupKind::Rack),
        (Vec2::new(480., 0.), PickupKind::Rack),
        (Vec2::ZERO, PickupKind::Speed),
        (Vec2::new(0., 296.), PickupKind::Crate),
    ] {
        commands.spawn_playing((Pickup { kind, at, wait: 0 }, Replicate::to_clients(NetworkTarget::All)));
    }
}

struct Start {
    attempt: usize,
    at: Vec2,
}

impl SpawnPoint for Start {
    type Position = Vec2;
    type Key = usize;
    fn position(&self) -> Vec2 {
        self.at
    }
    fn spawn_key(&self) -> usize {
        self.attempt
    }
    fn available(&self) -> bool {
        WALLS.iter().all(|(middle, half)| ((self.at - middle).abs() - half).max_element() > RADIUS)
    }
}

/// Start at the player's usual edge. After a knockout prefer open ground far from opponents.
fn starting_place(slot: usize, times: u32, threats: &[Vec2]) -> Vec2 {
    let starts: [Start; 20] = std::array::from_fn(|attempt| {
        let turn = (slot as f32 * 0.381_966 + times as f32 * 0.27 + attempt as f32 * 0.05).fract();
        Start { attempt, at: Vec2::from_angle(turn * std::f32::consts::TAU) * (ARENA - RADIUS * 3.0) }
    });
    safest_spawn(&starts, threats).expect("arena has open starts").at
}

fn give_fighter(enters: On<PlayerEnters>, mut commands: Commands) {
    let player = &enters.player;
    commands.spawn_for_player(
        player,
        (
            Fighter { slot: player.slot, name: player.name.clone() },
            Position(starting_place(player.slot, 0, &[])),
            Rotation::default(),
            LinearVelocity::default(),
            Health(HEALTH),
            Shield::default(),
            Points::default(),
            Gun::default(),
            Boosts::default(),
            Projectiles::default(),
        ),
    );
}

/// Everyone can be bumped into and shot at, but this copy only moves what it simulates.
fn give_body(
    new: Query<Entity, (With<Fighter>, Without<Collider>)>,
    ours: Query<Entity, (With<Fighter>, Simulated, Without<RigidBody>)>,
    mut commands: Commands,
) {
    for fighter in &new {
        commands.entity(fighter).insert((Collider::circle(RADIUS), Shootable));
    }
    for fighter in &ours {
        commands.entity(fighter).insert((RigidBody::Dynamic, LockedAxes::ROTATION_LOCKED));
    }
}

fn walk(
    mut fighters: Query<
        (&ActionState<Steer>, &mut LinearVelocity, &mut Rotation, &mut Boosts),
        (With<Fighter>, Simulated),
    >,
) {
    for (input, mut velocity, mut rotation, mut boosts) in &mut fighters {
        let speed = modified_stat(MoveSpeed, SPEED, &boosts.0, 0.0..=SPEED * 2.);
        velocity.0 = input.0.velocity(speed);
        if !boosts.0.is_empty() {
            tick_effects(&mut boosts.0);
        }
        if input.0.aim.is_finite() {
            rotation.set_if_neq(Rotation::radians(input.0.aim));
        }
    }
}

struct Inventory<'a> {
    id: Entity,
    gun: Mut<'a, Gun>,
    boosts: Option<Mut<'a, Boosts>>,
    shield: Option<Mut<'a, Shield>>,
}
type Collector<'a> = FighterTarget<Inventory<'a>>;

impl PickupRule<Collector<'_>> for Pickup {
    fn pickup_position(&self) -> Vec2 {
        self.at
    }

    fn pickup_radius(&self) -> f32 {
        RADIUS + 15.
    }

    fn pickup_mode(&self) -> PickupMode {
        PickupMode::Automatic
    }

    fn eligible(&self, actor: &Collector<'_>) -> bool {
        let Inventory { gun, boosts, shield, .. } = &actor.data;
        self.ready()
            && match self.kind {
                PickupKind::Crate => boosts.is_some() && shield.is_some(),
                PickupKind::Speed => boosts.is_some(),
                PickupKind::Rack => gun.spare().is_none(),
                PickupKind::Dropped { owner, .. } => gun.spare().is_none() && owner != Some(actor.slot),
            }
    }
}

/// The host resolves simultaneous arrivals by distance, then player slot.
fn take_pickups(
    mut pickups: Query<(Entity, &mut Pickup)>,
    mut fighters: Query<(Entity, &Fighter, &Position, &mut Gun, Option<&mut Boosts>, Option<&mut Shield>)>,
    seed: Res<Seed>,
    mut loot_rng: Local<Option<Rng>>,
    rounds: Query<&Round>,
    mut commands: Commands,
) {
    if rounds.iter().any(|r| r.phase != RoundPhase::Playing) {
        return;
    }
    for (id, mut pickup) in &mut pickups {
        if !pickup.ready() {
            continue;
        }
        // The former owner must step away before reclaiming the gun.
        if let PickupKind::Dropped { rounds, owner: Some(slot) } = pickup.kind
            && !fighters
                .iter()
                .any(|(_, f, at, ..)| f.slot == slot && at.0.distance(pickup.at) <= pickup.pickup_radius())
        {
            pickup.kind = PickupKind::Dropped { rounds, owner: None };
        }
        let candidates = fighters
            .iter_mut()
            .map(|(id, fighter, at, gun, boosts, shield)| fighter.target(at, Inventory { id, gun, boosts, shield }));
        let Some(closest) = pickup_winner(&*pickup, PickupMode::Automatic, candidates) else {
            continue;
        };
        let Inventory { id: actor, mut gun, boosts, shield } = closest.data;
        match pickup.kind {
            PickupKind::Crate => {
                let rng = loot_rng.get_or_insert_with(|| Rng::new(seed.0));
                let found = open_crate(rng, &mut gun, &mut boosts.unwrap(), &mut shield.unwrap());
                commands.play_cue(actor, found);
            }
            PickupKind::Rack => gun.take_carbine(MAGAZINE),
            PickupKind::Speed => {
                apply_effect(&mut boosts.unwrap().0, Speed(64 * 4));
            }
            PickupKind::Dropped { rounds, .. } => {
                gun.take_carbine(rounds);
                commands.entity(id).despawn();
                continue;
            }
        }
        pickup.restart();
    }
}

fn leave_carbine(commands: &mut Commands, gun: &mut Gun, slot: usize, at: Vec2) {
    if let Some(rounds) = gun.drop_carbine() {
        let kind = PickupKind::Dropped { rounds, owner: Some(slot) };
        commands.spawn_playing((
            Pickup { kind, at, wait: 0 },
            DiscardAfter(30 * 64),
            Replicate::to_clients(NetworkTarget::All),
        ));
    }
}

fn drop_carbine(
    mut fighters: Query<(&Fighter, &ActionState<Steer>, &Position, &mut Gun)>,
    rounds: Query<&Round>,
    mut commands: Commands,
) {
    if rounds.iter().any(|r| r.phase != RoundPhase::Playing) {
        return;
    }
    for (fighter, input, at, mut gun) in &mut fighters {
        if input.0.drop_carbine {
            leave_carbine(&mut commands, &mut gun, fighter.slot, at.0);
        }
    }
}

fn shoot(
    mut fighters: Query<
        (Entity, &ActionState<Steer>, &Position, &mut Gun, &mut Projectiles),
        (With<Fighter>, Simulated),
    >,
    rounds: Query<&Round>,
    mut commands: Commands,
) {
    let over = rounds.iter().any(|r| r.phase != RoundPhase::Playing);
    for (shooter, input, from, mut gun, mut projectiles) in &mut fighters {
        if over {
            continue;
        }
        if input.0.switch != gun.switching {
            gun.switching = input.0.switch;
            if gun.switching {
                gun.switch();
            }
        }
        if gun.reloading() {
            if tick_action(&mut *gun).is_none() {
                continue;
            }
            gun.refill();
        }
        if input.0.reload && start_action(&mut *gun, ReloadMagazine) {
            continue;
        }
        if !gun.ready() || !input.0.fire || !input.0.aim.is_finite() || !gun.try_consume(1) {
            continue;
        }
        if matches!(gun.weapon(), Weapon::Carbine { .. }) {
            gun.restart();
        }
        gun.shots += 1;
        let towards = Vec2::from_angle(input.0.aim);
        // Seen from above, nothing falls. Elsewhere, `with_gravity` lets it.
        projectiles.launch(Projectile::new(from.0, towards * SHOT_SPEED));
        // Their own copy and the one in charge both say so, and everyone sees it once.
        let muzzle = if gun.weapon() == Weapon::Sidearm { 1.6 } else { 2.2 };
        commands.play_cue(shooter, Shot { from: from.0 + towards * RADIUS * muzzle, towards });
    }
}

/// A shot arrived. Only the copy in charge hears of it, so it alone says who was hurt.
fn hurt(
    hit: On<ProjectileHit>,
    mut everyone: Query<(&Fighter, &mut Health, &mut Points, &mut Gun)>,
    positions: Query<(&Fighter, &Position)>,
    mut boosts: Query<&mut Boosts>,
    mut shields: Query<&mut Shield>,
    rounds: Query<&Round>,
    mut commands: Commands,
) {
    // Some are still in the air when the round is over.
    if rounds.iter().any(|r| r.phase != RoundPhase::Playing || r.mode == Mode::Survival) {
        return;
    }
    let Ok((victim, mut health, _, mut weapon)) = everyone.get_mut(hit.target) else { return };
    let absorbed = shields.get_mut(hit.target).is_ok_and(|mut shield| {
        // Even hits that get through an empty shield postpone recovery.
        shield.delay_regeneration();
        shield.try_consume(1)
    });
    let down = !absorbed && damage(&mut *health, 1).killed;
    commands.play_cue(hit.target, Struck { at: hit.at, down, absorbed });
    if !down {
        return;
    }
    health.0 = HEALTH;
    if let Ok(mut shield) = shields.get_mut(hit.target) {
        *shield = Shield::default();
    }
    if let Ok((_, at)) = positions.get(hit.target) {
        leave_carbine(&mut commands, &mut weapon, victim.slot, at.0);
    }
    weapon.reset();
    if let Ok(mut effects) = boosts.get_mut(hit.target) {
        effects.0.clear();
    }
    let (who, slot) = (victim.name.clone(), victim.slot);
    let Ok((fighter, _, mut points, gun)) = everyone.get_mut(hit.shooter) else { return };
    if rounds.iter().all(|r| r.mode == Mode::Skirmish) {
        points.0 += 1;
    }
    let threats: Vec<_> = positions.iter().filter(|(f, _)| f.slot != slot).map(|(_, at)| at.0).collect();
    commands.entity(hit.target).insert(Position(starting_place(slot, gun.shots, &threats)));
    commands.send_to(To::All, Down { who, by: fighter.name.clone() });
}

/// Someone has enough points: let that sink in, then go on.
/// The round as the service wants to know it: teams by their place, and how
/// many points each player made. Players who left have none.
fn ranked_result(standings: &[(usize, u32)], ranked: Option<&RankedMatch>, players: &Query<&Player>) -> RankedResult {
    let Some(ranked) = ranked else { return default() };
    let points = |account: u64| {
        let slot = players.iter().find(|p| p.account == Some(account))?.slot;
        standings.iter().find(|(s, _)| *s == slot).map(|(_, points)| *points)
    };
    let scores: Vec<_> = ranked.players.iter().map(|p| Points(points(p.account).unwrap_or_default())).collect();
    // In a free-for-all each player has a team. Equal totals share a place.
    let totals: Vec<_> = (0..ranked.teams()).map(|team| team_score(team, ranked.players.iter().zip(&scores))).collect();
    let places = totals.iter().map(|own| 1 + totals.iter().filter(|p| *p > own).count() as u32);
    let result = RankedResult::new(places);
    ranked.players.iter().zip(scores).fold(result, |r, (p, n)| r.count(p.account, "takedowns", n.score().into()))
}

/// Nobody keeps points from before everyone was there.
fn start_over(_: On<RankedStarts>, mut rounds: Query<&mut Round>, mut points: Query<&mut Points>, mut gear: Gear) {
    gear.reset();
    for mut round in &mut rounds {
        *round = Round::default();
    }
    for mut points in &mut points {
        points.0 = 0;
    }
}

#[derive(bevy::ecs::system::SystemParam)]
struct Gear<'w, 's> {
    fighters: Query<
        'w,
        's,
        (
            &'static Fighter,
            &'static mut Health,
            &'static mut Position,
            &'static mut Rotation,
            &'static mut LinearVelocity,
            &'static mut Projectiles,
        ),
    >,
    guns: Query<'w, 's, &'static mut Gun>,
    shields: Query<'w, 's, &'static mut Shield>,
    clinics: Query<'w, 's, &'static mut Clinic>,
    boosts: Query<'w, 's, &'static mut Boosts>,
    pickups: Query<'w, 's, (Entity, &'static mut Pickup)>,
    commands: Commands<'w, 's>,
}

impl Gear<'_, '_> {
    fn reset(&mut self) {
        // Ranked warmup and back-to-back rounds reuse the same fighter entities.
        for (fighter, mut health, mut position, mut rotation, mut velocity, mut shots) in &mut self.fighters {
            health.0 = HEALTH;
            position.0 = starting_place(fighter.slot, 0, &[]);
            *rotation = Rotation::default();
            *velocity = LinearVelocity::default();
            *shots = Projectiles::default();
        }
        for mut clinic in &mut self.clinics {
            *clinic = Clinic::default();
        }
        for mut shield in &mut self.shields {
            *shield = Shield::default();
        }
        for mut gun in &mut self.guns {
            gun.reset();
        }
        for mut effects in &mut self.boosts {
            effects.0.clear();
        }
        for (id, mut pickup) in &mut self.pickups {
            if matches!(pickup.kind, PickupKind::Dropped { .. }) {
                self.commands.entity(id).despawn();
            } else {
                pickup.set_remaining(0);
            }
        }
    }
}

fn finish_round(
    mut rounds: Query<&mut Round>,
    mut fighters: Query<(&Fighter, &mut Points)>,
    mut gear: Gear,
    session: Res<Session>,
    ranked: Option<Res<RankedMatch>>,
    players: Query<&Player>,
    mut over: MessageWriter<RoundOver>,
    mut commands: Commands,
) {
    let Ok(mut round) = rounds.single_mut() else { return };
    if round.phase == RoundPhase::Playing {
        if round.mode == Mode::Survival {
            if round.winner.is_none() {
                return;
            }
        } else {
            let Some(winner) = winning_player(&FirstToScore(POINTS_TO_WIN), fighters.iter()) else { return };
            round.winner = Some(winner.name.clone());
        }
        let standings = standings(fighters.iter());
        commands.end_ranked(ranked_result(&standings, ranked.as_deref(), &players));
        over.write(RoundOver { standings });
    }
    let rules = ArenaRules { won: round.winner.is_some(), hosting: *session == Session::Hosting };
    let Some(next) = advance_round(&mut round.phase, &rules) else {
        return;
    };
    *round = Round { mode: round.mode, ..default() };
    gear.reset();
    for (_, mut points) in &mut fighters {
        points.0 = 0;
    }
    // Friends go back to the lobby; alone or on a server the next round starts.
    if matches!(next, NextRound::Lobby) {
        commands.end_match();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switching_out_of_a_reload_cannot_bypass_the_delay_after_a_shot() {
        let mut gun = Gun::default();
        gun.take_carbine(11);
        gun.set_remaining(CARBINE_DELAY - 1);
        assert!(start_action(&mut gun, ReloadMagazine));
        assert!(tick_action(&mut gun).is_none());
        gun.switch();
        assert_eq!(gun.remaining(), CARBINE_DELAY - 1);
        gun.switch();
        assert!(!gun.ready());
        assert_eq!(gun.charges(), 11);
    }

    #[test]
    fn nobody_starts_inside_a_wall() {
        for slot in 0..64 {
            for times in 0..20 {
                assert_ne!(starting_place(slot, times, &[]), Vec2::ZERO, "no place for {slot}");
            }
        }
    }
}
