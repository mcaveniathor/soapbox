use super::*;

/// Drift Salvage keeps one manual checkpoint.
pub const SLOT: u32 = 0;
/// Automatic checkpoints have their own slot, separate from manual saves.
pub const AUTOSAVE_SLOT: u32 = 1;

/// Ask Soapbox to save after crew actions or on the player's timer.
pub fn autosave(app: &mut App) {
    app.add_autosave(AUTOSAVE_SLOT, capture).add_observer(
        |cue: On<Cue<Notice>>, mut requests: MessageWriter<AutosaveRequested>| {
            if !matches!(cue.what, Notice::Repaired) {
                requests.write(AutosaveRequested);
            }
        },
    );
}

pub(super) const EDGE: Vec2 = Vec2::new(136., 54.);
const WRECKS: [Vec2; 2] = [Vec2::new(-64., -40.), Vec2::new(64., -40.)];

#[derive(Serialize, Deserialize, Clone, Copy)]
enum Location {
    Deck(Vec2),
    Hands,
}

#[derive(Resource, Serialize, Deserialize)]
pub(super) struct Checkpoint {
    host: Vec2,
    #[serde(default)]
    frost: Exposure,
    #[serde(default = "full_air")]
    air: Need,
    wrecks: [bool; 2],
    traded: bool,
    can: Option<Location>,
    spanner: Location,
}

fn full_air() -> Need {
    Need(AIR)
}
impl SaveGame for Checkpoint {
    const VERSION: u32 = 1;
    fn validate(&self) -> Result<(), String> {
        if self.frost.0 > 64 || self.air.0 > AIR {
            return Err("Invalid suit readings".into());
        }
        for location in [Some(Location::Deck(self.host)), self.can, Some(self.spanner)] {
            if let Some(Location::Deck(at)) = location
                && !at.abs().cmple(EDGE).all()
            {
                return Err("Position outside the deck".into());
            }
        }
        if self.traded && self.wrecks.contains(&true) {
            return Err("The patch costs both piles of scrap".into());
        }
        if matches!((self.can, self.spanner), (Some(Location::Hands), Location::Hands)) {
            return Err("Only one item fits in a pilot's hands".into());
        }
        Ok(())
    }
}

/// Save the current solo or hosted mission. Guests leave their equipment
/// on the deck so that another crew can finish the job.
pub fn save_mission(world: &mut World) -> Result<(), SaveError> {
    if *world.resource::<State<Screen>>().get() != Screen::Playing
        || !matches!(world.resource::<Session>(), Session::Local | Session::Hosting)
    {
        return Err(SaveError::Invalid("Only the pilot in charge can save a mission".into()));
    }
    let checkpoint = capture(world)?.ok_or_else(|| SaveError::Invalid("The relay is already repaired".into()))?;
    world.resource::<SaveGames>().save(SLOT, &checkpoint)
}

fn capture(world: &mut World) -> Result<Option<Checkpoint>, SaveError> {
    let invalid = || SaveError::Invalid("No active mission".into());
    let mission = world.query::<&Mission>().single(world).map_err(|_| invalid())?;
    if mission.restored() {
        return Ok(None);
    }
    let traded = mission.cargo.amount(Patch) > 0;
    let host = world.query::<&Player>().iter(world).find(|p| p.host).ok_or_else(invalid)?.slot;
    let mut pilots = world.query::<&Pilot>();
    let mut position = |slot| pilots.iter(world).find(|p| p.slot == slot).map(|p| p.at);
    let mut wrecks = [false; 2];
    let mut can = None;
    let mut spanner = None;
    let mut objects = world.try_query::<(&Salvage, Option<&Item>)>().ok_or_else(invalid)?;
    for (object, item) in objects.iter(world) {
        let location = match item.and_then(Item::in_hands_of) {
            Some(slot) if slot == host => Location::Hands,
            Some(slot) => Location::Deck(position(slot).unwrap_or(object.at)),
            None => Location::Deck(object.at),
        };
        match object.kind {
            Kind::Wreck => wrecks[WRECKS.iter().position(|at| *at == object.at).ok_or_else(invalid)?] = true,
            Kind::Can => can = Some(location),
            Kind::Spanner => spanner = Some(location),
        }
    }
    let checkpoint = Checkpoint {
        host: position(host).ok_or_else(invalid)?,
        frost: pilots.iter(world).find(|p| p.slot == host).ok_or_else(invalid)?.frost,
        air: pilots.iter(world).find(|p| p.slot == host).ok_or_else(invalid)?.air,
        wrecks,
        traded,
        can,
        spanner: spanner.ok_or_else(invalid)?,
    };
    Ok(Some(checkpoint))
}

/// Load before starting a solo mission or starting the host's lobby.
/// A bad file leaves everyone on the current screen.
pub fn resume_mission(world: &mut World) -> Result<(), SaveError> {
    resume_from(world, SLOT)
}

/// Continue the last automatic checkpoint alone or with the current crew.
pub fn resume_autosave(world: &mut World) -> Result<(), SaveError> {
    resume_from(world, AUTOSAVE_SLOT)
}

fn resume_from(world: &mut World, slot: u32) -> Result<(), SaveError> {
    let hosting = match (world.resource::<Session>(), world.resource::<State<Screen>>().get()) {
        (Session::None, Screen::Menu) => false,
        (Session::Hosting, Screen::Lobby) => true,
        _ => return Err(SaveError::Invalid("Resume from the main menu or host lobby".into())),
    };
    let checkpoint = world.resource::<SaveGames>().load::<Checkpoint>(slot)?;
    world.insert_resource(checkpoint);
    if hosting {
        world.commands().start_match();
    } else {
        world.resource_mut::<NextState<Screen>>().set(Screen::Playing);
    }
    Ok(())
}

#[derive(Resource)]
pub(super) struct HostStart {
    frost: Exposure,
    air: Need,
    pub at: Vec2,
    gear: Option<Kind>,
}

fn spawn_gear(commands: &mut Commands, kind: Kind, at: Vec2, item: Item) {
    let mut gear = commands.spawn_playing((Salvage { kind, at }, item, Replicate::to_clients(NetworkTarget::All)));
    if kind == Kind::Can {
        let mut can = Stock::new([(Fuel, 1)]).unwrap();
        can.add(Fuel, 1).unwrap();
        gear.insert(can);
    }
}

pub(super) fn enter(enters: On<PlayerEnters>, mut commands: Commands, start: Option<Res<HostStart>>) {
    let slot = enters.player.slot;
    let mut frost = Exposure(0);
    let mut air = full_air();
    let mut at = Vec2::new((slot / 2) as f32 * 20., if slot.is_multiple_of(2) { -8. } else { 10. });
    if enters.player.host
        && let Some(start) = start
    {
        at = start.at;
        frost = start.frost;
        air = start.air;
        // Spawn held gear with its carrier so cleanup never finds it orphaned.
        if let Some(kind) = start.gear {
            spawn_gear(&mut commands, kind, at, Item { held: Some(Held { by: slot, place: HANDS }), ..default() });
        }
        commands.remove_resource::<HostStart>();
    }
    commands.spawn_for_player(&enters.player, (Pilot { slot, at, frost, air }, Carrier { number: slot, places: 1 }));
}

pub(super) fn setup(mut commands: Commands, saved: Option<Res<Checkpoint>>) {
    let fresh = Checkpoint {
        host: Vec2::new(0., -8.),
        frost: default(),
        air: full_air(),
        wrecks: [true; 2],
        traded: false,
        can: Some(Location::Deck(Vec2::new(-112., -8.))),
        spanner: Location::Deck(Vec2::new(0., 40.)),
    };
    let state = saved.as_deref().unwrap_or(&fresh);
    let public = || Replicate::to_clients(NetworkTarget::All);
    commands.spawn_playing((Drone { at: state.host, ..default() }, public()));
    let mut cargo = Stock::new([(Scrap, 2), (Patch, 1), (Fuel, 1), (Signal, 1)]).unwrap();
    let mut shop = Stock::new([(Scrap, 2), (Patch, 1)]).unwrap();
    shop.add(Patch, 1).unwrap();
    for (at, present) in WRECKS.into_iter().zip(state.wrecks) {
        if present {
            let mut stock = Stock::new([(Scrap, 1)]).unwrap();
            stock.add(Scrap, 1).unwrap();
            commands.spawn_playing((Salvage { kind: Kind::Wreck, at }, stock, public()));
        } else {
            cargo.add(Scrap, 1).unwrap();
        }
    }
    if state.traded {
        cargo.trade(&mut shop, &PATCH_OFFER).unwrap();
    }
    let mut gear = None;
    for (kind, location) in [(Kind::Can, state.can), (Kind::Spanner, Some(state.spanner))] {
        match location {
            Some(Location::Deck(at)) => spawn_gear(&mut commands, kind, at, Item::default()),
            Some(Location::Hands) => gear = Some(kind),
            None => cargo.add(Fuel, 1).unwrap(),
        }
    }
    commands.spawn_playing((Mission { cargo, shop, repair: None, phase: RoundPhase::Playing }, public()));
    if saved.is_some() {
        commands.insert_resource(HostStart { at: state.host, gear, frost: state.frost, air: state.air });
        commands.remove_resource::<Checkpoint>();
    }
}
