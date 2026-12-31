//! Supplies, rechargeable shields and the field hospital.
use super::*;

/// Each charge stops one projectile. Only the host resolves hits and recovery.
#[derive(Component, Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Shield {
    cells: u32,
    wait: u32,
}

impl Default for Shield {
    fn default() -> Self {
        Self { cells: 2, wait: 0 }
    }
}

impl HasCharges for Shield {
    fn charges(&self) -> u32 {
        self.cells
    }
    fn capacity(&self) -> u32 {
        2
    }
    fn set_charges(&mut self, charges: u32) {
        self.cells = charges.min(self.capacity());
    }
}

impl HasProgress for Shield {
    fn progress(&self) -> f32 {
        self.cells as f32 / self.capacity() as f32
    }
}

impl Regenerating for Shield {
    fn regeneration_interval(&self) -> u32 {
        2 * 64
    }
    fn regeneration_delay(&self) -> u32 {
        5 * 64
    }
    fn regeneration_remaining(&self) -> u32 {
        self.wait
    }
    fn set_regeneration_remaining(&mut self, ticks: u32) {
        self.wait = ticks;
    }
}

/// Center of the green field hospital.
pub const CLINIC: Vec2 = Vec2::new(0., -296.);
/// Half the width of the square treatment area.
pub const CLINIC_HALF: f32 = 54.;

struct TreatmentArea;

impl TriggerZone for TreatmentArea {
    type Position = Vec2;
    fn contains(&self, at: Vec2) -> bool {
        (at - CLINIC).abs().cmple(Vec2::splat(CLINIC_HALF)).all()
    }
}

#[derive(Component, Default)]
pub(super) struct Clinic(ZoneOccupants<Entity>);

pub(super) fn recover(
    mut clinic: Single<&mut Clinic>,
    round: Single<&Round>,
    mut shields: Query<&mut Shield>,
    fighters: Query<(Entity, &Position), With<Fighter>>,
    mut health: Query<&mut Health>,
) {
    if round.phase != RoundPhase::Playing {
        return;
    }
    for mut shield in &mut shields {
        if !shield.is_full() || shield.regeneration_remaining() > 0 {
            regenerate(&mut *shield);
        }
    }
    // A full second inside buys one point. Leaving interrupts treatment.
    let events = clinic.0.update(&TreatmentArea, fighters.iter().map(|(id, at)| (id, at.0)));
    for event in events {
        if let ZoneEvent::Stayed(id) = event
            && clinic.0.ticks_inside(id).is_multiple_of(64)
            && let Ok(mut hp) = health.get_mut(id)
            && hp.0 < HEALTH
        {
            hp.0 += 1;
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum Supply {
    Cell,
    Sprint,
    Rifle,
}

struct CrateLoot {
    armed: bool,
}

impl LootTable for CrateLoot {
    type Item = Supply;

    fn entries(&self) -> &[LootEntry<Supply>] {
        const CONTENTS: [LootEntry<Supply>; 3] = [
            LootEntry::guaranteed(Supply::Cell, 1..=1),
            LootEntry::weighted(Supply::Sprint, 2, 4..=8),
            LootEntry::weighted(Supply::Rifle, 1, 6..=12),
        ];
        // Never replace a carried weapon or its magazine.
        if self.armed { &CONTENTS[..2] } else { &CONTENTS }
    }
}

/// Rewards from opening the supply crate.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default)]
pub struct Supplies {
    /// Cells that fit in the shield.
    pub cells: u32,
    /// Rounds in the new carbine, or zero for a sprint.
    pub rounds: u32,
    /// Seconds of speed, or zero for a carbine.
    pub seconds: u32,
}

pub(super) fn open_crate(rng: &mut Rng, gun: &mut Gun, boosts: &mut Boosts, shield: &mut Shield) -> Supplies {
    let loot = CrateLoot { armed: gun.spare().is_some() };
    let mut found = Supplies::default();
    for (item, quantity) in roll_loot(&loot, rng) {
        match item {
            Supply::Cell => found.cells = shield.replenish(quantity),
            Supply::Sprint => {
                apply_effect(&mut boosts.0, Speed(quantity * 64));
                found.seconds = quantity;
            }
            Supply::Rifle => {
                gun.take_carbine(quantity as u8);
                found.rounds = quantity;
            }
        }
    }
    found
}
