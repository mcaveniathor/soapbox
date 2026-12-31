//! Drift Salvage. The host owns the cargo and machines. Each player predicts their own flight.

mod checkpoint;
use Supply::*;
pub use checkpoint::{AUTOSAVE_SLOT, SLOT, autosave, resume_autosave, resume_mission, save_mission};
use checkpoint::{EDGE, enter, setup};
use serde::{Deserialize, Serialize};
use soapbox::prelude::*;

/// Configure the same four seats for local and online games.
pub fn game() -> Game {
    Game::new("drift_salvage", "Drift Salvage", env!("CARGO_PKG_VERSION"))
        .online_version(concat!(env!("CARGO_PKG_VERSION"), "-escort"))
        .max_players(4)
}

/// Trading post at the upper left of the deck.
pub const EXCHANGE: Vec2 = Vec2::new(-112., 32.);
/// The damaged antenna on the right.
pub const RELAY: Vec2 = Vec2::new(112., 8.);
const REACH: f32 = 19.;

/// A player in deck coordinates. Only the owner predicts movement.
#[derive(Component, Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
pub struct Pilot {
    /// The player's carrier number.
    pub slot: usize,
    /// Position on the deck.
    pub at: Vec2,
}

impl PlayerOwned for Pilot {
    fn player_slot(&self) -> usize {
        self.slot
    }
}

impl Targetable for Pilot {
    type Position = Vec2;
    type Key = usize;

    fn target_position(&self) -> Vec2 {
        self.at
    }

    fn target_key(&self) -> usize {
        self.slot
    }
}

impl Interactor for Pilot {
    type Position = Vec2;

    fn interaction_origin(&self) -> Vec2 {
        self.at
    }

    fn reach(&self) -> f32 {
        REACH
    }
}

impl Ease for Pilot {
    fn interpolating_curve_unbounded(from: Self, to: Self) -> impl Curve<Self> {
        FunctionCurve::new(Interval::EVERYWHERE, move |t| Pilot { slot: to.slot, at: from.at.lerp(to.at, t) })
    }
}

/// Shared escort that follows the crew member carrying mission supplies.
#[derive(Component, Serialize, Deserialize, Clone, Copy, PartialEq, Debug, Default)]
pub struct Drone {
    /// Current position above the deck.
    pub at: Vec2,
    velocity: Vec2,
}

impl SteeringAgent for Drone {
    type Position = Vec2;

    fn position(&self) -> Vec2 {
        self.at
    }

    fn velocity(&self) -> Vec2 {
        self.velocity
    }

    fn max_speed(&self) -> f32 {
        96.
    }

    fn max_acceleration(&self) -> f32 {
        384.
    }
}

impl Ease for Drone {
    fn interpolating_curve_unbounded(from: Self, to: Self) -> impl Curve<Self> {
        FunctionCurve::new(Interval::EVERYWHERE, move |t| Drone { at: from.at.lerp(to.at, t), ..to })
    }
}

// Follow the fuel first, then the spanner. A stable slot breaks ties.
fn escort(mut drone: Single<&mut Drone>, deck: Deck, time: Res<Time>) {
    let Some(pilot) = deck.pilots.iter().min_by_key(|pilot| {
        let priority = match deck.hands(pilot.slot) {
            Some((_, Kind::Can)) => 0,
            Some((_, Kind::Spanner)) => 1,
            _ => 2,
        };
        (priority, pilot.slot)
    }) else {
        return;
    };
    let dock = (pilot.at + Vec2::new(-15., 6.)).clamp(-EDGE, EDGE);
    let dt = time.delta_secs();
    let drone = &mut **drone;
    drone.velocity = arrive(drone, dock, 24., dt);
    drone.at = (drone.at + drone.velocity * dt).clamp(-EDGE, EDGE);
}

/// Requested flight direction, limited to unit length by the rules.
#[derive(Serialize, Deserialize, Reflect, Clone, PartialEq, Debug, Default, MapEntities)]
pub struct Fly(pub Vec2);

impl MovementInput for Fly {
    type Direction = Vec2;

    fn direction(&self) -> Vec2 {
        self.0
    }
}

/// One button press sent to the host.
#[derive(Clone, Copy, Serialize, Deserialize, Debug)]
pub enum Order {
    /// Collect, trade or operate the nearest machine.
    Use,
    /// Leave the held item at the current position.
    Drop,
    /// Give the held item to a nearby pilot with free hands.
    Pass,
}

/// Shared cargo and the signal produced by the repaired relay.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Supply {
    /// Metal recovered from the two wrecks.
    Scrap,
    /// Part sold at the exchange.
    Patch,
    /// One charge for the relay.
    Fuel,
    /// A completed repair.
    Signal,
}

/// A finite store shared by the crew, the exchange or one object.
pub type Stock = Stockpile<Supply>;

struct PatchOffer;

impl TradeOffer for PatchOffer {
    type Kind = Supply;
    fn give(&self) -> &[(Supply, u64)] {
        &[(Scrap, 2)]
    }
    fn receive(&self) -> &[(Supply, u64)] {
        &[(Patch, 1)]
    }
}

struct Repair;

impl Recipe for Repair {
    type Kind = Supply;

    fn ingredients(&self) -> &[(Supply, u64)] {
        &[(Fuel, 1), (Patch, 1)]
    }

    fn products(&self) -> &[(Supply, u64)] {
        &[(Signal, 1)]
    }
}

/// The two sides of the trade. A late joiner receives the current balances.
#[derive(Component, Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Mission {
    /// Supplies any pilot can spend.
    pub cargo: Stock,
    /// Finite inventory at the exchange.
    pub shop: Stock,
    /// Play continues until the host acknowledges the restored signal.
    pub phase: RoundPhase,
    // Checkpoints retain supplies. A new crew starts any unfinished repair again.
    repair: Option<(usize, u32)>,
}

/// Goals in hint priority order. The crew can deliver fuel at any time.
pub const OBJECTIVES: [Step; 4] = [Step::Collect, Step::Buy, Step::FuelRelay, Step::Restore];

/// A goal derived from the replicated stockpiles, also after loading a save.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Recover both piles.
    Collect,
    /// Exchange the scrap for a patch.
    Buy,
    /// Deliver the fuel can.
    FuelRelay,
    /// Install the patch with the spanner.
    Restore,
}

impl Objective<Mission> for Step {
    type Id = Self;
    fn id(&self) -> Self {
        *self
    }

    fn progress(&self, mission: &Mission) -> f32 {
        // The shop keeps spent scrap. The signal accounts for consumed fuel.
        let cargo = &mission.cargo;
        match self {
            Self::Collect => (cargo.amount(Scrap) + mission.shop.amount(Scrap)) as f32 / 2.,
            Self::Buy => f32::from(mission.shop.amount(Patch) == 0),
            Self::FuelRelay => (cargo.amount(Fuel) + cargo.amount(Signal)) as f32,
            Self::Restore => cargo.amount(Signal) as f32,
        }
    }

    fn available(&self, mission: &Mission) -> bool {
        match self {
            Self::Collect | Self::FuelRelay => true,
            Self::Buy => Self::Collect.complete(mission),
            Self::Restore => Self::Buy.complete(mission) && Self::FuelRelay.complete(mission),
        }
    }
}

impl Mission {
    /// Whether the crew repaired the relay.
    pub fn restored(&self) -> bool {
        matches!(self.phase, RoundPhase::Celebrating(_) | RoundPhase::Finished)
    }
}

impl TimedAction for Mission {
    type Action = usize;

    fn action(&self) -> Option<(usize, u32)> {
        self.repair
    }

    fn action_duration(&self, _: &usize) -> u32 {
        2 * 64
    }

    fn set_action(&mut self, action: Option<(usize, u32)>) {
        self.repair = action;
    }
}

struct MissionRules<'a> {
    mission: &'a Mission,
    confirmed: Option<Session>,
}

impl RoundRules for MissionRules<'_> {
    type Next = Session;

    fn finished(&self) -> bool {
        AllObjectivesComplete(&OBJECTIVES).evaluate(self.mission).is_some()
    }

    fn after_round(&self) -> Option<Session> {
        self.confirmed
    }
}

/// Objects found on the deck.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Kind {
    /// A portable fuel supply.
    Can,
    /// The tool used to finish repairs.
    Spanner,
    /// A single pile of scrap.
    Wreck,
}

impl Equippable for Kind {
    type Slot = usize;
    fn compatible_with(&self, place: &usize) -> bool {
        *place == HANDS && matches!(self, Self::Spanner | Self::Can)
    }
}

/// Flight speed changes while a pilot carries heavy gear.
#[derive(PartialEq, Eq)]
pub struct FlightSpeed;

impl StatModifier for Kind {
    type Stat = FlightSpeed;

    fn stat(&self) -> FlightSpeed {
        FlightSpeed
    }

    fn modifier(&self) -> Modifier {
        Modifier::Percent(if *self == Kind::Can { -25. } else { 0. })
    }
}

/// A pickup and the place where it rests when nobody holds it.
#[derive(Component, Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Salvage {
    /// Which object the player can use.
    pub kind: Kind,
    /// Position on the deck.
    pub at: Vec2,
}

struct DeckPickup<'a> {
    object: &'a Salvage,
    item: Option<&'a Item>,
    stock: Option<&'a Stock>,
}

impl PickupRule<Pilot> for DeckPickup<'_> {
    fn pickup_position(&self) -> Vec2 {
        self.object.at
    }

    fn pickup_mode(&self) -> PickupMode {
        PickupMode::Manual
    }

    fn pickup_radius(&self) -> f32 {
        REACH
    }

    fn eligible(&self, _: &Pilot) -> bool {
        let stocked = |kind| self.stock.is_some_and(|s| s.amount(kind) > 0);
        match self.object.kind {
            Kind::Wreck => stocked(Scrap),
            kind => self.item.is_some_and(|i| i.held.is_none()) && (kind != Kind::Can || stocked(Fuel)),
        }
    }
}

/// One successful action for the crew to see.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub enum Notice {
    /// One pile was salvaged.
    Collected,
    /// The crew bought the patch.
    Traded,
    /// The relay received fuel.
    Fueled,
    /// The signal is back online.
    Repaired,
    /// Another pilot took the held item.
    Passed,
    /// The held item returned to the deck.
    Dropped,
    /// A pilot picked up a tool or can.
    PickedUp,
}

/// Register the same messages, components and simulation on every copy.
pub fn rules(app: &mut App) {
    replicate!(app; Mission, Stock, Salvage, Drone, Pilot => predict());
    app.linear_interpolate::<Pilot>()
        .linear_interpolate::<Drone>()
        .add_player_input::<Fly>()
        .add_player_message::<Order>()
        .add_cue::<Notice>()
        .add_observer(enter)
        .add_systems(OnEnter(Screen::Playing), setup.run_if(in_charge))
        .add_systems(
            FixedUpdate,
            (fly, (interact, escort).chain().run_if(in_charge)).chain().run_if(in_state(Screen::Playing)),
        );
}

fn fly(mut pilots: Query<(&mut Pilot, &ActionState<Fly>), Simulated>, gear: Query<(&Salvage, &Item)>, time: Res<Time>) {
    for (mut pilot, input) in &mut pilots {
        let held =
            gear.iter().filter(|(_, item)| item.in_hands_of() == Some(pilot.slot)).map(|(object, _)| &object.kind);
        let speed = modified_stat(FlightSpeed, 64., held, 0.0..=64.);
        let step = input.0.displacement(speed, time.delta_secs());
        pilot.at = (pilot.at + step).clamp(-EDGE, EDGE);
    }
}

/// An action chosen from this copy's world. Entity IDs never cross the network.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Task {
    /// Take scrap from this wreck.
    Collect(Entity),
    /// Pick up the specified tool or can.
    Take(Entity),
    /// Buy the patch.
    Trade,
    /// Empty this can into the relay.
    FuelRelay(Entity),
    /// Install the patch with the spanner.
    Repair,
    /// Give the held object to this pilot slot.
    PassTo(usize),
}

struct Relay<'a> {
    cargo: &'a Stock,
    held: Option<(Entity, Kind)>,
}

struct RepairZone;

impl TriggerZone for RepairZone {
    type Position = Vec2;

    fn contains(&self, at: Vec2) -> bool {
        at.distance(RELAY) <= REACH
    }
}

enum RepairNeed {
    InRange,
    Supplies,
    Tool,
}

const REPAIR_NEEDS: [RepairNeed; 3] = [RepairNeed::InRange, RepairNeed::Supplies, RepairNeed::Tool];

impl Requirement<(&Pilot, &Relay<'_>)> for RepairNeed {
    type Failure = &'static str;

    fn check(&self, &(pilot, relay): &(&Pilot, &Relay<'_>)) -> Result<(), Self::Failure> {
        match self {
            Self::InRange if !RepairZone.contains(pilot.at) => Err("Move closer to the relay"),
            Self::Supplies if !relay.cargo.can_craft(&Repair) => {
                Err(if relay.cargo.amount(Fuel) == 0 { "Bring the fuel can" } else { "Buy a patch at the exchange" })
            }
            Self::Tool if !matches!(relay.held, Some((_, Kind::Spanner))) => Err("Bring the spanner"),
            _ => Ok(()),
        }
    }
}

impl Interactable<Pilot> for Relay<'_> {
    type Action = Task;

    fn interaction(&self, pilot: &Pilot) -> Option<InteractionChoice<Task>> {
        Some(if let Some((can, Kind::Can)) = self.held {
            InteractionChoice::available(Task::FuelRelay(can), "Fuel relay")
        } else if let Some(reason) = first_failure(&REPAIR_NEEDS, &(pilot, self)) {
            InteractionChoice::blocked(reason)
        } else {
            InteractionChoice::available(Task::Repair, "Repair relay")
        })
    }
}

struct Recipient<'a> {
    pilot: &'a Pilot,
    hands_full: bool,
}

impl Interactable<Pilot> for Recipient<'_> {
    type Action = Task;

    fn interaction(&self, actor: &Pilot) -> Option<InteractionChoice<Task>> {
        let slot = self.pilot.slot;
        if actor.slot == slot {
            return None;
        }
        Some(if self.hands_full {
            InteractionChoice::blocked("Crewmate's hands full")
        } else {
            InteractionChoice::available(Task::PassTo(slot), format!("Pass to P{}", slot + 1))
        })
    }
}

/// Read the same replicated objects for prompts and for the host's decisions.
#[derive(bevy::ecs::system::SystemParam)]
pub struct Deck<'w, 's> {
    pilots: Query<'w, 's, &'static Pilot>,
    objects: Query<'w, 's, (Entity, &'static Salvage, Option<&'static Item>, Option<&'static Stock>)>,
}

impl Deck<'_, '_> {
    fn hands(&self, slot: usize) -> Option<(Entity, Kind)> {
        self.objects
            .iter()
            .find_map(|(id, object, item, _)| (item?.in_hands_of() == Some(slot)).then_some((id, object.kind)))
    }

    /// Choose a free-handed recipient. Slots break ties, independent of query order.
    pub fn pass(&self, pilot: &Pilot) -> Option<InteractionChoice<Task>> {
        self.hands(pilot.slot)?;
        let mut nearby = Interactions::for_actor(pilot);
        for other in &self.pilots {
            let recipient = Recipient { pilot: other, hands_full: self.hands(other.slot).is_some() };
            nearby.target(other.at, other.slot, pilot, &recipient);
        }
        nearby.finish()
    }

    /// Resolve Use in the current world. Each object has a stable tie-break key.
    pub fn use_nearby(&self, pilot: &Pilot, mission: &Mission) -> Option<InteractionChoice<Task>> {
        let mut nearby = Interactions::for_actor(pilot);
        let held = self.hands(pilot.slot);
        let cargo = &mission.cargo;
        if mission.restored() {
            return None;
        }
        if mission.shop.amount(Patch) == 0 {
            nearby.blocked(EXCHANGE, 0, "Patch sold");
        } else if !cargo.can_trade(&mission.shop, &PatchOffer) {
            nearby.blocked(EXCHANGE, 0, "Need 2 scrap");
        } else {
            nearby.offer(EXCHANGE, 0, Task::Trade, "Trade 2 scrap for a patch");
        }
        if mission.action().is_some() {
            nearby.blocked(RELAY, 1, "Repair in progress");
        } else {
            nearby.target(RELAY, 1, pilot, &Relay { cargo, held });
        }
        for (id, object, item, stock) in &self.objects {
            // The host repeats this check for each order, including when an
            // earlier order emptied an object awaiting deferred despawn.
            if !can_pick_up(&DeckPickup { object, item, stock }, pilot, PickupMode::Manual) {
                continue;
            }
            let at = object.at;
            match object.kind {
                Kind::Wreck => nearby.offer(at, if at.x < 0. { 2 } else { 3 }, Task::Collect(id), "Collect scrap"),
                Kind::Can | Kind::Spanner => {
                    let (key, label) =
                        if object.kind == Kind::Can { (4, "Take fuel can") } else { (5, "Take spanner") };
                    if held.is_some() {
                        nearby.blocked(at, key, "Drop or pass your gear first");
                    } else {
                        nearby.offer(at, key, Task::Take(id), label);
                    }
                }
            }
        }
        nearby.finish()
    }
}

// Read again for every order. Earlier orders in this tick can change which
// objects are held, the contents of the shop or who has free hands.
fn interact(
    mut orders: MessageReader<FromPlayer<Order>>,
    players: Query<&Player>,
    pilots: Query<(Entity, &Pilot)>,
    mut mission: Single<&mut Mission>,
    mut deck: ParamSet<(Deck, Items, Query<&mut Salvage>, Query<&mut Stock>)>,
    session: Res<Session>,
    mut commands: Commands,
) {
    let mut confirmed = None;
    let mut started = false;
    for order in orders.read() {
        let mission = &mut **mission;
        let Ok(player) = players.get(order.player) else { continue };
        let slot = player.slot;
        let Some((actor, pilot)) = find_owned(player, pilots) else { continue };
        if mission.restored() {
            if matches!(order.message, Order::Use) && player.host {
                confirmed = Some(*session);
            }
            continue;
        }
        let choice = match order.message {
            Order::Use => deck.p0().use_nearby(pilot, mission),
            Order::Pass => deck.p0().pass(pilot),
            Order::Drop => {
                if let Some(id) = deck.p1().put_down(slot) {
                    deck.p2().get_mut(id).unwrap().at = pilot.at;
                    commands.play_cue(actor, Notice::Dropped);
                }
                continue;
            }
        };
        let Some(task) = choice.and_then(InteractionChoice::into_action) else { continue };
        let event = match task {
            Task::PassTo(other) if deck.p1().give(slot, other) => Notice::Passed,
            Task::Take(id) => {
                let kind = deck.p2().get(id).unwrap().kind;
                if !deck.p1().equip(slot, HANDS, id, &kind) {
                    continue;
                }
                Notice::PickedUp
            }
            Task::Trade if mission.cargo.trade(&mut mission.shop, &PatchOffer).is_ok() => Notice::Traded,
            Task::Repair => {
                started |= start_action(mission, slot);
                continue;
            }
            Task::Collect(id) | Task::FuelRelay(id) => {
                let fuel = matches!(task, Task::FuelRelay(_));
                let kind = if fuel { Fuel } else { Scrap };
                if deck.p3().get_mut(id).unwrap().transfer(&mut mission.cargo, kind, 1).is_err() {
                    continue;
                }
                commands.entity(id).despawn();
                if fuel {
                    deck.p1().put_down(slot);
                    Notice::Fueled
                } else {
                    Notice::Collected
                }
            }
            _ => continue,
        };
        commands.play_cue(actor, event);
    }

    if mission.action().is_none() && confirmed.is_none() {
        return;
    }
    // Apply handoffs and drops first, including on the last tick of a repair.
    let mission = &mut **mission;
    if let Some((slot, _)) = mission.action() {
        let relay = Relay { cargo: &mission.cargo, held: deck.p0().hands(slot) };
        let operator = pilots.iter().find(|(_, pilot)| pilot.slot == slot && all_of(&REPAIR_NEEDS, &(*pilot, &relay)));
        if let Some((actor, _)) = operator {
            if !started && tick_action(mission).is_some() && mission.cargo.craft(&Repair).is_ok() {
                commands.play_cue(actor, Notice::Repaired);
            }
        } else {
            cancel_action(mission);
        }
    }

    let mut phase = mission.phase;
    let next = advance_round(&mut phase, &MissionRules { mission, confirmed });
    mission.phase = phase;
    match next {
        Some(Session::Local) => commands.leave_match(),
        Some(_) => commands.end_match(),
        None => {}
    }
}
