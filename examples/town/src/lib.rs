//! Alder Bay. The client submits plans to a fixed-tick town simulation.
use Lot::*;
use serde::{Deserialize, Serialize};
use soapbox::prelude::*;

/// Columns in the town plan.
pub const WIDTH: usize = 13;
/// Rows in the town plan.
pub const HEIGHT: usize = 8;
/// Number of lots, including water.
pub const CELLS: usize = WIDTH * HEIGHT;
/// Town hall anchors the road network.
pub const HALL: usize = 3 * WIDTH + 6;
/// Simulation ticks between tax payments.
pub const DAY: u32 = 5 * 64;
/// Four seasons of seven days each.
pub const CALENDAR: Calendar = Calendar { ticks_per_day: DAY, days_per_season: 7, seasons: 4 };
/// The manual save slot.
pub const SLOT: u32 = 0;

/// Use the same game settings in the client and headless tests.
pub fn game() -> Game {
    Game::new("alder_bay", "Alder Bay", env!("CARGO_PKG_VERSION"))
}

/// What occupies a tile on the map.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Lot {
    /// The unbuildable bay.
    Water,
    /// An empty site, also the result of demolition.
    Grass,
    /// A site that supplies timber when first developed.
    Grove,
    /// The permanent center of town.
    Hall,
    /// Connects neighboring lots to town hall.
    Road,
    /// A cottage that houses residents.
    Home,
    /// Feeds residents.
    Farm,
    /// Increases timber production.
    Mill,
    /// Increases the number of taxable residents.
    Market,
    /// Adds beds to nearby cottages.
    Park,
}

/// Building tools use the same cost and help text for mouse previews and orders.
/// Grass is the bulldozer's result.
pub const TOOLS: [Lot; 7] = [Road, Home, Farm, Mill, Market, Park, Grass];

impl Lot {
    /// Name of the building or tool in the sidebar.
    pub fn name(self) -> &'static str {
        match self {
            Water => "Bay",
            Grass => "Remove",
            Grove => "Woods",
            Hall => "Town hall",
            Road => "Road",
            Home => "Cottage",
            Farm => "Farm",
            Mill => "Sawmill",
            Market => "Market",
            Park => "Park",
        }
    }

    /// Planning hint for the selected tool.
    pub fn help(self) -> &'static str {
        match self {
            Road => "Extend a road from town hall or another connected road.",
            Home => "Homes for 4. A nearby park adds space for 2 more.",
            Farm => "Feeds 8 residents. Costs 2 coins per day.",
            Mill => "Adds 2 timber every 2 seconds. Costs 3 coins per day.",
            Market => "Collect taxes from 8 more residents. Costs 2 coins per day.",
            Park => "Improves homes within 2 blocks. Costs 1 coin per day.",
            Grass => "Remove a building or road for half its coin cost.",
            _ => "",
        }
    }

    /// Coins and timber required to build on a lot.
    pub fn cost(self) -> (u32, u32) {
        match self {
            Road => (3, 0),
            Home => (18, 5),
            Farm => (16, 4),
            Mill => (24, 6),
            Market => (22, 6),
            Park => (12, 3),
            _ => (0, 0),
        }
    }
}

fn water(i: usize) -> bool {
    i % WIDTH < [2, 2, 1, 1, 2, 3, 4, 5][i / WIDTH]
}

/// The lots sharing an edge with a given lot.
pub fn neighbors(i: usize) -> impl Iterator<Item = usize> {
    let (x, y) = (i % WIDTH, i / WIDTH);
    [
        (x > 0).then(|| i - 1),
        (x + 1 < WIDTH).then(|| i + 1),
        (y > 0).then(|| i - WIDTH),
        (y + 1 < HEIGHT).then(|| i + WIDTH),
    ]
    .into_iter()
    .flatten()
}

struct ParkArea(usize);
impl TriggerZone for ParkArea {
    type Position = usize;
    fn contains(&self, i: usize) -> bool {
        (self.0 % WIDTH).abs_diff(i % WIDTH) + (self.0 / WIDTH).abs_diff(i / WIDTH) <= 2
    }
}

loot_table! { Clearing: () { entries: guaranteed((), 2..=5) } }

/// How fast the simulation runs while the player builds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Pace {
    /// Allow construction but freeze the economy.
    Paused,
    /// Advance once per fixed tick.
    Normal,
    /// Advance three times per fixed tick.
    Fast,
}

/// Timber on hand and the timer until the next delivery.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lumber {
    amount: u32,
    wait: u32,
    mills: u32,
}

impl HasCharges for Lumber {
    fn charges(&self) -> u32 {
        self.amount
    }
    fn capacity(&self) -> u32 {
        120
    }
    fn set_charges(&mut self, n: u32) {
        self.amount = n;
    }
}

impl Regenerating for Lumber {
    fn regeneration_interval(&self) -> u32 {
        128
    }
    fn regeneration_amount(&self) -> u32 {
        1 + 2 * self.mills
    }
    fn regeneration_remaining(&self) -> u32 {
        self.wait
    }
    fn set_regeneration_remaining(&mut self, ticks: u32) {
        self.wait = ticks;
    }
}

/// All the state needed to save and resume a town.
#[derive(Component, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Town {
    lots: Vec<Lot>,
    /// Money available for construction and upkeep.
    pub coins: u32,
    /// The town stockpile.
    pub lumber: Lumber,
    /// People who currently live in town.
    pub residents: u32,
    /// Current day, starting at one.
    pub day: u32,
    /// Current simulation speed.
    pub pace: Pace,
    /// Whether the town has ever earned its charter.
    pub chartered: bool,
    #[serde(default = "building_queue")]
    construction: ProductionQueue<(usize, Lot)>,
    elapsed: u32,
    seed: u64,
}

const BUILD_LIMIT: usize = 16;
fn building_queue() -> ProductionQueue<(usize, Lot)> {
    ProductionQueue::new(BUILD_LIMIT)
}

/// Services and upkeep calculated from the current road network.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Economy {
    /// Total capacity of connected cottages.
    pub beds: u32,
    /// Number of people the farms can feed.
    pub food: u32,
    /// Sawmills producing timber.
    pub mills: u32,
    /// Markets able to collect taxes.
    pub markets: u32,
    /// Parks with road access.
    pub parks: u32,
    /// Daily taxes minus upkeep at the current population.
    pub net: i32,
    /// Roads and buildings cut off from town hall.
    pub offline: u32,
}

impl Economy {
    /// Number of residents with both housing and food.
    pub fn capacity(self) -> u32 {
        self.beds.min(self.food)
    }
    /// Whether the town qualifies for a charter today.
    pub fn meets_goal(self, residents: u32) -> bool {
        residents >= 32 && self.capacity() >= 32 && self.markets >= 3 && self.parks >= 2 && self.net > 0
    }
}

/// Rebuilt after edits and on load. Streets and occupied sites are tracked
/// separately so a chain of houses cannot substitute for a road.
pub struct Network {
    /// Lots with access to town hall, including empty building sites.
    pub active: [bool; CELLS],
    /// What the connected part of town provides.
    pub economy: Economy,
}

impl Town {
    /// Start a village with a fixed coastline and seeded woodland.
    pub fn new(seed: u64) -> Self {
        let mut random = Rng::new(seed);
        let mut lots: Vec<_> = (0..CELLS)
            .map(|i| {
                if water(i) {
                    Water
                } else if random.chance(0.25) {
                    Grove
                } else {
                    Grass
                }
            })
            .collect();
        for x in 4..=9 {
            lots[4 * WIDTH + x] = Road;
        }
        for y in 1..=3 {
            lots[y * WIDTH + 7] = Road;
        }
        for (x, y, lot) in [
            (6, 3, Hall),
            (5, 3, Home),
            (6, 5, Home),
            (8, 2, Home),
            (4, 5, Farm),
            (6, 2, Farm),
            (8, 5, Mill),
            (9, 3, Market),
            (6, 1, Park),
            (10, 4, Grass),
            (10, 3, Grass),
        ] {
            lots[y * WIDTH + x] = lot;
        }
        Self {
            lots,
            coins: 135,
            lumber: Lumber { amount: 42, wait: 0, mills: 1 },
            residents: 8,
            day: 1,
            pace: Pace::Normal,
            chartered: false,
            construction: building_queue(),
            elapsed: 0,
            seed,
        }
    }

    /// Lots in row order from the top left.
    pub fn lots(&self) -> &[Lot] {
        &self.lots
    }

    /// Trace the roads from town hall and calculate connected services.
    pub fn network(&self) -> Network {
        let mut active = [false; CELLS];
        active[HALL] = true;
        let mut open = vec![HALL];
        let mut roads = 0;
        while let Some(i) = open.pop() {
            for n in neighbors(i) {
                if active[n] {
                    continue;
                }
                active[n] = true;
                if self.lots[n] == Road {
                    open.push(n);
                    roads += 1;
                }
            }
        }
        let mut e = Economy::default();
        let parks: Vec<_> = self
            .lots
            .iter()
            .enumerate()
            .filter(|&(i, &lot)| active[i] && lot == Park)
            .map(|(i, _)| ParkArea(i))
            .collect();
        for (i, &lot) in self.lots.iter().enumerate() {
            if !active[i] {
                if !matches!(lot, Water | Grass | Grove) {
                    e.offline += 1;
                }
                continue;
            }
            match lot {
                Home => e.beds += if parks.iter().any(|p| p.contains(i)) { 6 } else { 4 },
                Farm => e.food += 8,
                Market => e.markets += 1,
                Park => e.parks += 1,
                Mill => e.mills += 1,
                _ => {}
            }
        }
        let taxes = 5 + 2 * self.residents.min(2 + 8 * e.markets);
        let upkeep = roads / 3 + e.food / 4 + 3 * e.mills + e.parks + 2 * e.markets;
        e.net = taxes as i32 - upkeep as i32;
        Network { active, economy: e }
    }

    /// First reason a plan cannot be carried out, in the order shown to the player.
    pub fn check(&self, index: usize, tool: Lot) -> Result<(), &'static str> {
        if self.construction.jobs().any(|j| j.output.0 == index) {
            return if tool == Grass { Ok(()) } else { Err("Under construction") };
        }
        if !matches!(tool, Grass | Road) && self.construction.jobs().len() >= BUILD_LIMIT {
            return Err("Builders are busy");
        }
        let plan = Plan { town: self, index, tool };
        first_failure(&[Permit::Site, Permit::Access, Permit::Funds], &plan).map_or(Ok(()), Err)
    }

    /// Reserved sites, in build order.
    pub fn projects(&self) -> impl ExactSizeIterator<Item = &WorkOrder<(usize, Lot)>> + Clone {
        self.construction.jobs()
    }

    fn build(&mut self, index: usize, tool: Lot) -> Result<(), &'static str> {
        let queued = self.projects().position(|j| j.output.0 == index);
        if tool == Grass
            && let Some(index) = queued
        {
            let (_, kind) = self.construction.cancel(index).unwrap();
            let (coins, wood) = kind.cost();
            self.coins = self.coins.saturating_add(coins);
            self.lumber.replenish(wood);
            return Ok(());
        }
        self.check(index, tool)?;
        let (cost, wood) = tool.cost();
        self.coins -= cost;
        self.lumber.try_consume(wood);
        if !matches!(tool, Grass | Road) {
            self.construction.enqueue((index, tool), 64).expect("capacity checked");
        } else {
            self.finish(index, tool);
        }
        Ok(())
    }

    // Keep room for reservations so cancelling a job always returns its timber.
    fn free_storage(&self) -> u32 {
        self.lumber.capacity().saturating_sub(self.projects().map(|j| j.output.1.cost().1).sum())
    }

    fn finish(&mut self, index: usize, tool: Lot) {
        let old = self.lots[index];
        if tool == Grass {
            self.coins = self.coins.saturating_add(old.cost().0 / 2);
        } else if old == Grove {
            // The yield belongs to this site, even across save and load.
            for (_, logs) in roll_loot(&Clearing, &mut Rng::new(self.seed ^ index as u64)) {
                self.lumber.replenish(logs.min(self.free_storage().saturating_sub(self.lumber.amount)));
            }
        }
        self.lots[index] = tool;
        self.lumber.mills = self.network().economy.mills;
    }

    fn tick(&mut self) {
        if let Some((index, tool)) = self.construction.advance(1, |_| true) {
            self.finish(index, tool);
        }
        regenerate(&mut self.lumber);
        self.lumber.amount = self.lumber.amount.min(self.free_storage());
        if !CALENDAR.tick(&mut self.day, &mut self.elapsed) {
            return;
        }
        let economy = self.network().economy;
        self.coins = self.coins.saturating_add_signed(economy.net);
        // Autumn market fair, once a year.
        if CALENDAR.scheduled(self.day, 15, 28) {
            self.coins = self.coins.saturating_add(5 * economy.markets);
        }
        let cap = economy.capacity();
        self.residents = if cap > self.residents {
            (self.residents + 2).min(cap)
        } else {
            self.residents.saturating_sub(2).max(cap)
        };
        self.chartered |= economy.meets_goal(self.residents);
    }
}

struct Plan<'a> {
    town: &'a Town,
    index: usize,
    tool: Lot,
}
enum Permit {
    Site,
    Access,
    Funds,
}

impl Requirement<Plan<'_>> for Permit {
    type Failure = &'static str;
    fn check(&self, plan: &Plan<'_>) -> Result<(), Self::Failure> {
        let Plan { town, index, tool } = *plan;
        let Some(&site) = town.lots.get(index) else { return Err("Outside town limits") };
        let (coins, wood) = tool.cost();
        match self {
            Self::Site if !TOOLS.contains(&tool) => Err("Choose a building tool"),
            Self::Site if site == Hall => Err("Town hall is protected"),
            Self::Site if site == Water => Err("Cannot build on water"),
            Self::Site if tool == Grass && matches!(site, Grass | Grove) => Err("Nothing to remove"),
            Self::Site if tool != Grass && !matches!(site, Grass | Grove) => Err("Remove the existing building first"),
            Self::Access if tool != Grass && !town.network().active[index] => Err("Extend a road from town hall first"),
            Self::Funds if coins > town.coins => Err("Not enough coins"),
            Self::Funds if wood > town.lumber.charges() => Err("Wait for more timber"),
            _ => Ok(()),
        }
    }
}

impl SaveGame for Town {
    const VERSION: u32 = 1;

    fn validate(&self) -> Result<(), String> {
        if self.lots.len() != CELLS
            || self
                .lots
                .iter()
                .enumerate()
                .any(|(i, &site)| water(i) != (site == Water) || (i == HALL) != (site == Hall))
        {
            return Err("Invalid coastline or town hall".into());
        }
        let mut sites = std::collections::HashSet::new();
        if self.construction.capacity() != BUILD_LIMIT
            || self.projects().len() > BUILD_LIMIT
            || self.projects().any(|j| {
                let (i, t) = j.output;
                !sites.insert(i)
                    || !matches!(self.lots.get(i), Some(Grass | Grove))
                    || !matches!(t, Home | Mill | Market | Farm | Park)
                    || j.duration != 64
                    || !(1..=64).contains(&j.remaining)
            })
        {
            return Err("Invalid building queue".into());
        }
        if self.lumber.amount > self.free_storage()
            || self.day == 0
            || self.elapsed >= DAY
            || self.residents > CELLS as u32 * 6
            || self.lumber.amount > self.lumber.capacity()
            || self.lumber.wait > self.lumber.regeneration_interval()
            || self.lumber.mills != self.network().economy.mills
        {
            return Err("Invalid town balances".into());
        }
        Ok(())
    }
}

/// A request applied in arrival order during the next fixed tick.
#[derive(Message, Clone, Copy)]
pub enum Order {
    /// Place the selected building, or use grass to remove one.
    Build(usize, Lot),
    /// Change how many simulation steps run per tick.
    Speed(Pace),
}

#[derive(Resource)]
struct Loaded(Town);

/// Load and validate the saved town before leaving the menu.
pub fn resume(world: &mut World) -> Result<(), SaveError> {
    let town = world.resource::<SaveGames>().load::<Town>(SLOT)?;
    world.insert_resource(Loaded(town));
    world.resource_mut::<NextState<Screen>>().set(Screen::Playing);
    Ok(())
}

fn start(mut commands: Commands, saved: Option<Res<Loaded>>, seed: Res<Seed>) {
    let town = saved.map_or_else(|| Town::new(seed.0), |s| s.0.clone());
    commands.remove_resource::<Loaded>();
    commands.spawn_playing(town);
}

fn simulate(mut orders: MessageReader<Order>, mut town: Single<&mut Town>) {
    for order in orders.read() {
        match *order {
            Order::Build(i, tool) => {
                let _ = town.build(i, tool);
            }
            Order::Speed(pace) => town.pace = pace,
        }
    }
    let steps = match town.pace {
        Pace::Paused => 0,
        Pace::Normal => 1,
        Pace::Fast => 3,
    };
    for _ in 0..steps {
        town.tick();
    }
}

/// Install the simulation without requiring a window or an input device.
pub fn rules(app: &mut App) {
    app.add_message::<Order>()
        .add_systems(OnEnter(Screen::Playing), start)
        .add_systems(FixedUpdate, simulate.run_if(in_state(Screen::Playing)));
}
