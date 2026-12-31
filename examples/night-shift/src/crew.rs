//! The crew chooses a specialty and one accessory at the getaway.
//! Only the host spends a charge or decides who receives the effect.
use super::*;

/// Radius of each support action, in world units.
pub const SUPPORT_RANGE: f32 = 44.;
const COOLDOWN: u32 = 8 * 64;

/// Each role helps its user and nearby standing teammates.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum Role {
    /// Restore two health points. Reviving still requires Use.
    Medic,
    /// Hide from guards, including those already aiming.
    Scout,
    /// Hide from security cameras.
    Tech,
    /// Absorb the next hit.
    Enforcer,
}

impl Role {
    const ALL: [Self; 4] = [Self::Medic, Self::Scout, Self::Tech, Self::Enforcer];

    /// The name shown above a runner.
    pub fn name(self) -> &'static str {
        match self {
            Self::Medic => "MEDIC",
            Self::Scout => "SCOUT",
            Self::Tech => "TECH",
            Self::Enforcer => "ENFORCER",
        }
    }

    /// Duration in fixed ticks. Healing is instant.
    pub fn duration(self) -> u32 {
        match self {
            Self::Medic => 0,
            Self::Scout => 3 * 64,
            Self::Tech => 7 * 64,
            Self::Enforcer => 6 * 64,
        }
    }

    fn apply(self, kit: &mut Gear) -> bool {
        match self {
            Self::Medic => kit.health.heal(2) > 0,
            _ => apply_effect(&mut kit.effects, TimedEffect::new(self, self.duration(), Stacking::Ignore)),
        }
    }
}

/// One accessory, independent of the runner's role.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum Accessory {
    /// Carry three ability charges instead of two.
    Battery,
    /// Reload in three quarters of a second.
    Loader,
    /// Carry an extra spare magazine.
    Pouch,
}

impl Accessory {
    fn next(self) -> Self {
        match self {
            Self::Battery => Self::Loader,
            Self::Loader => Self::Pouch,
            Self::Pouch => Self::Battery,
        }
    }

    /// Spare magazines after resupplying at the van.
    pub fn spares(self) -> u8 {
        SPARES + u8::from(self == Self::Pouch)
    }

    /// Delay when swapping magazines.
    pub fn reload_ticks(self) -> u32 {
        if self == Self::Loader { 48 } else { RELOAD }
    }

    fn ability(self) -> AbilityCharges {
        AbilityCharges::new(if self == Self::Battery { 3 } else { 2 }, COOLDOWN)
    }
}

/// The host locks each runner's choices on their first step outside the bay.
#[derive(Component, Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Loadout {
    /// Which support action the player can perform.
    pub role: Role,
    /// The player's equipment choice.
    pub accessory: Accessory,
    /// Remaining uses and time until the next activation.
    pub ability: AbilityCharges,
    /// Returning for ammunition never resets the loadout.
    pub locked: bool,
}

impl Loadout {
    pub(super) fn new(slot: usize) -> Self {
        let accessory = Accessory::Battery;
        Self { role: Role::ALL[slot % Role::ALL.len()], accessory, ability: accessory.ability(), locked: false }
    }
}

impl Gear {
    /// Time until a particular role's protection wears off. Zero means inactive.
    pub fn protection(&self, role: Role) -> u32 {
        self.effects.iter().find(|effect| effect.kind() == role).map_or(0, HasLifetime::ticks_left)
    }

    /// Whether this runner benefits from a support action now.
    pub fn benefits(&self, role: Role) -> bool {
        !self.health.is_dead()
            && if role == Role::Medic { self.health.is_injured() } else { self.protection(role) == 0 }
    }
}

/// Support can reach through open doors. The bay shutters and closed vault block it.
pub fn in_support_range(from: Vec2, to: Vec2, walls: &Walls) -> bool {
    from.distance(to) <= SUPPORT_RANGE && walls.clear(from, to)
}

pub(super) fn support(
    mut orders: MessageReader<FromPlayer<Order>>,
    players: Query<&Player>,
    runners: Query<(Entity, &Runner)>,
    mut loadouts: Query<&mut Loadout>,
    mut gear: Query<&mut Gear>,
    level: Single<(&Floor, &Job)>,
    mut commands: Commands,
) {
    let (floor, job) = *level;
    if job.finished() {
        orders.clear();
        return;
    }
    for (id, runner) in runners {
        let mut loadout = loadouts.get_mut(id).unwrap();
        if !loadout.locked && room_at(runner.at) != BAY {
            loadout.locked = true;
        }
        if !loadout.ability.ready() {
            loadout.ability.tick();
        }
        let mut kit = gear.get_mut(id).unwrap();
        if !kit.effects.is_empty() {
            tick_effects(&mut kit.effects);
        }
    }

    let walls = std::cell::LazyCell::new(|| floor.walls(job.stage));
    for order in orders.read() {
        let Ok(player) = players.get(order.player) else { continue };
        let Some((id, actor)) = find_owned(player, runners) else { continue };
        if gear.get(id).unwrap().health.is_dead() {
            continue;
        }
        let mut loadout = loadouts.get_mut(id).unwrap();
        let role = loadout.role;
        match order.message {
            Order::NextRole if !loadout.locked => {
                let i = Role::ALL.iter().position(|&r| r == role).unwrap();
                loadout.role = Role::ALL[(i + 1) % Role::ALL.len()];
            }
            Order::NextAccessory if !loadout.locked => {
                let accessory = loadout.accessory.next();
                loadout.accessory = accessory;
                loadout.ability = accessory.ability();
                gear.get_mut(id).unwrap().spares = accessory.spares();
            }
            Order::Support if room_at(actor.at) != BAY && loadout.ability.available() => {
                // A failed request should not mark the loadout for replication.
                let mut ability = loadout.ability;
                let helped = ability.activate_for(runners, |(target, runner)| {
                    let mut kit = gear.get_mut(target).unwrap();
                    if !kit.benefits(role) || !in_support_range(actor.at, runner.at, &walls) {
                        return false;
                    }
                    let applied = role.apply(&mut kit);
                    if applied {
                        commands.play_cue(target, Signal::Support(role, runner.at));
                    }
                    applied
                });
                if helped > 0 {
                    loadout.ability = ability;
                }
            }
            _ => {}
        }
    }
}
