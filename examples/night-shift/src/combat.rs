//! The host picks a clear target, checks ammunition, and resolves hits.
//! The client can use the same searches for the sight and revive prompt.
use super::*;

/// Minimum ticks between successful shots.
pub const FIRE_INTERVAL: u32 = 18;
/// Full replacement magazines available after visiting the getaway.
pub const SPARES: u8 = 2;
/// Ticks to load a full magazine.
pub const RELOAD: u32 = 80;
/// Ticks a guard must hold the same target in sight to fire.
pub const AIM: u32 = 64;
/// Ticks before a disabled guard returns to duty.
pub const RECOVERY: u32 = 8 * 64;

/// The part of a runner's condition that only the host changes.
#[derive(Component, Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Gear {
    /// Zero means the runner needs a teammate's help.
    pub health: HitPoints,
    /// Six rounds with a timed reload.
    pub gun: Magazine,
    /// Fresh magazines left outside the bay.
    pub spares: u8,
    /// Protections applied by nearby crew members.
    pub effects: Vec<TimedEffect<Role>>,
}

impl Default for Gear {
    fn default() -> Self {
        Self { health: HitPoints::new(4), gun: Magazine::new(6), spares: SPARES, effects: Vec::new() }
    }
}

impl Gear {
    fn reload(&mut self, accessory: Accessory) {
        if self.spares > 0 && self.gun.reload(accessory.reload_ticks()) {
            self.spares -= 1;
        }
    }
}

/// A guard's combat state. Cameras have no weapon or health.
#[derive(Component, Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Guard {
    /// Four hits disable the guard.
    pub health: HitPoints,
    /// How many ticks until a disabled guard gets back up.
    pub recovery: u32,
    /// Consecutive ticks aiming at one runner.
    pub aim: AimLock<usize>,
    // Unique on this floor, even if two patrols cross.
    start: IVec2,
}

impl Guard {
    pub(super) fn new(start: IVec2) -> Self {
        Self { health: HitPoints::new(4), recovery: 0, aim: AimLock::new(AIM), start }
    }
}

/// Pick the closest active guard through open doors. Ties use the guard's
/// original post, so both copies agree regardless of entity IDs.
pub fn target<'a>(
    at: Vec2,
    walls: &Walls,
    guards: impl Iterator<Item = (Entity, &'a Watch, &'a Guard)>,
) -> Option<Entity> {
    if room_at(at) == BAY {
        return None;
    }
    guards
        .filter(|(_, w, g)| {
            !g.health.is_dead() && at.distance(w.at) <= Sensor::Guard.cone().range && walls.clear(at, w.at)
        })
        .min_by(|(_, a, ga), (_, b, gb)| {
            at.distance_squared(a.at)
                .total_cmp(&at.distance_squared(b.at))
                .then_with(|| ga.start.to_array().cmp(&gb.start.to_array()))
        })
        .map(|(id, _, _)| id)
}

/// Closest downed teammate within reach and clear of walls.
pub fn rescue<'a>(
    at: Vec2,
    walls: &Walls,
    crew: impl Iterator<Item = (Entity, &'a Runner, &'a Gear)>,
) -> Option<Entity> {
    crew.filter(|(_, r, g)| g.health.is_dead() && at.distance(r.at) <= REACH && walls.clear(at, r.at))
        .min_by(|(_, a, _), (_, b, _)| {
            at.distance_squared(a.at).total_cmp(&at.distance_squared(b.at)).then_with(|| a.slot.cmp(&b.slot))
        })
        .map(|(id, _, _)| id)
}

pub(super) fn weapons(
    mut orders: MessageReader<FromPlayer<Order>>,
    players: Query<&Player>,
    runners: Query<(Entity, &Runner)>,
    mut gear: Query<(&Runner, &Loadout, &mut Gear)>,
    mut guards: Query<(Entity, &mut Watch, &mut Guard)>,
    mut minds: Query<&mut security::Mind>,
    mut sounds: MessageWriter<Disturbance>,
    mut level: Single<(&Floor, &mut Job)>,
    mut commands: Commands,
) {
    let (floor, job) = &mut *level;
    if job.finished() {
        orders.clear();
        return;
    }
    for (runner, loadout, mut kit) in &mut gear {
        if kit.health.is_dead() {
            continue;
        }
        if kit.gun.cooldown() > 0 || kit.gun.reload_remaining() > 0 {
            kit.gun.tick();
        }
        if room_at(runner.at) == BAY && kit.spares < loadout.accessory.spares() {
            kit.spares = loadout.accessory.spares();
            if kit.gun.is_empty() {
                kit.reload(loadout.accessory);
            }
        }
    }
    for (_, _, mut guard) in &mut guards {
        if guard.recovery > 0 {
            guard.recovery -= 1;
            if guard.recovery == 0 {
                guard.health.heal(u32::MAX);
            }
        }
    }
    for order in orders.read() {
        if !matches!(order.message, Order::Fire | Order::Reload) {
            continue;
        }
        let Ok(player) = players.get(order.player) else { continue };
        let Some((id, runner)) = find_owned(player, runners) else { continue };
        let Ok((_, loadout, mut kit)) = gear.get_mut(id) else { continue };
        if kit.health.is_dead() {
            continue;
        }
        if matches!(order.message, Order::Reload) {
            kit.reload(loadout.accessory);
            continue;
        }
        let Some(enemy) = target(runner.at, &floor.walls(job.stage), guards.iter()) else { continue };
        if !kit.gun.fire(FIRE_INTERVAL) {
            continue;
        }
        if kit.gun.is_empty() {
            kit.reload(loadout.accessory);
        }
        sounds.write(Disturbance::new(runner, 210.));
        let (_, mut watch, mut guard) = guards.get_mut(enemy).unwrap();
        if damage(&mut guard.health, 1).killed {
            guard.recovery = RECOVERY;
            guard.aim.tick(None);
            minds.get_mut(enemy).unwrap().knock_out(&mut watch);
        } else if let Some(direction) = (runner.at - watch.at).try_normalize() {
            watch.facing = direction;
        }
        if !job.alarmed {
            job.alarmed = true;
            commands.play_cue(id, Signal::Alarm(runner.at));
        }
        commands.play_cue(id, Signal::Shot { from: runner.at, to: watch.at, hostile: false });
    }
}

#[derive(Message)]
pub(super) struct Strike {
    pub shooter: Entity,
    pub from: Vec2,
    pub slot: usize,
}

pub(super) fn hits(
    mut strikes: MessageReader<Strike>,
    mut crew: Query<(&mut Runner, &mut Gear)>,
    mut items: Items,
    mut bags: Query<&mut Bag>,
    mut job: Single<&mut Job>,
    mut commands: Commands,
) {
    if job.finished() {
        strikes.clear();
        return;
    }
    for hit in strikes.read() {
        let Some((runner, mut kit)) = crew.iter_mut().find(|(r, _)| r.slot == hit.slot) else { continue };
        if kit.health.is_dead() {
            continue;
        }
        commands.play_cue(hit.shooter, Signal::Shot { from: hit.from, to: runner.at, hostile: true });
        if kit.protection(Role::Enforcer) > 0 {
            kit.effects.retain(|effect| effect.kind() != Role::Enforcer);
            continue;
        }
        if damage(&mut kit.health, 1).killed {
            kit.effects.clear();
            if let Some(id) = items.put_down(runner.slot) {
                bags.get_mut(id).unwrap().at = runner.at;
            }
        }
    }
    // Only the movement gate needs rollback history. Keep ammo and health
    // authoritative and snapshot the gate after both revives and hits.
    let mut wiped = !crew.is_empty();
    for (mut runner, kit) in &mut crew {
        let down = kit.health.is_dead();
        if runner.down != down {
            runner.down = down;
        }
        wiped &= down;
    }
    // Also handle a last standing teammate disconnecting.
    if wiped {
        job.failed = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn guard(at: Vec2) -> Watch {
        Watch { at, facing: Vec2::X, sensor: Sensor::Guard, suspicion: 0., investigating: None }
    }

    #[test]
    fn targeting_respects_cover_range_and_stable_ties() {
        let floor = Floor::generate(17);
        let walls = floor.walls(Stage::Search);
        let west = Guard::new(IVec2::NEG_X);
        let east = Guard::new(IVec2::X);
        let a = Entity::from_raw_u32(1).unwrap();
        let b = Entity::from_raw_u32(2).unwrap();
        let left = guard(Vec2::NEG_X * 10.);
        let right = guard(Vec2::X * 10.);
        let pair = [(a, &right, &east), (b, &left, &west)];
        assert_eq!(target(Vec2::ZERO, &walls, pair.into_iter()), Some(b));
        assert_eq!(target(Vec2::ZERO, &walls, pair.into_iter().rev()), Some(b));
        assert_eq!(target(Vec2::X, &walls, pair.into_iter()), Some(a));
        let mut out = east.clone();
        damage(&mut out.health, 4);
        assert_eq!(target(Vec2::X, &walls, [(a, &right, &out), (b, &left, &west)].into_iter()), Some(b));
        let shot = |x| target(Vec2::ZERO, &walls, [(a, &guard(Vec2::X * x), &east)].into_iter());
        assert_eq!(shot(66.), Some(a));
        assert_eq!(shot(67.), None);
        let vault = guard(center(floor.vault));
        let from = center(IVec2::ONE) + Vec2::X * 32.;
        assert_eq!(target(from, &walls, [(a, &vault, &east)].into_iter()), None);
        assert_eq!(target(from, &floor.walls(Stage::Open), [(a, &vault, &east)].into_iter()), Some(a));
    }

    #[test]
    fn a_wall_blocks_a_revive_even_within_reach() {
        let floor = Floor::generate(17);
        let walls = floor.walls(Stage::Open);
        let id = Entity::from_raw_u32(1).unwrap();
        let mut kit = Gear::default();
        damage(&mut kit.health, 4);
        let revive = |y, distance| {
            let at = Vec2::new(34., y);
            let other = Runner { slot: 1, at: at + Vec2::X * distance, ..default() };
            rescue(at, &walls, [(id, &other, &kit)].into_iter())
        };
        assert_eq!(revive(18., 16.), None);
        assert_eq!(revive(0., REACH), Some(id));
        assert_eq!(revive(0., REACH + 1.), None);
    }
}
