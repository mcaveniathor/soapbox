//! Supplies that a game stores, moves, trades and uses up.
//!
//! Give each container a [`Stockpile`]. The game names the kinds of supplies
//! and chooses a whole unit for each, such as rounds or millilitres. With
//! `items`, put an `Item` and a stockpile on the same can so the fuel goes
//! with it when it changes hands.
//!
//! A crew delivers fuel to a station. If the workshop can't make a kit,
//! the generator can still use the fuel on the same tick.
//!
//! ```
//! use soapbox::prelude::*;
//! use Supply::*;
//!
//! #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
//! enum Supply { Scrap, Fuel, Kit }
//!
//! let mut can = Stockpile::new([(Fuel, 2)])?;
//! let mut station = Stockpile::new([(Scrap, 12), (Fuel, 4), (Kit, 2)])?;
//! can.add(Fuel, 2)?;
//! station.add(Scrap, 3)?;
//! can.transfer(&mut station, Fuel, 1)?;
//! station.convert(&[(Scrap, 3), (Fuel, 1)], &[(Kit, 1)])?;
//! assert_eq!(station.amount(Kit), 1);
//! assert_eq!(can.amount(Fuel), 1);
//! # Ok::<(), StockError<Supply>>(())
//! ```
//!
//! Run the rules in `FixedUpdate` in the order the game chooses. With
//! multiplayer, use `.run_if(in_charge)` for changes. Derive `Serialize` and
//! `Deserialize` on the game's supply type and register
//! `app.component::<Stockpile<Supply>>().replicate()` on every copy.
//! The container's replication target decides who sees its contents.

mod definitions;
mod station;
pub use definitions::{StaticRecipe, StaticTradeOffer};
pub use station::{CraftError, CraftingStation};

use std::collections::BTreeMap;
use std::fmt;

use bevy::prelude::Component;
#[cfg(feature = "multiplayer")]
use serde::{Deserialize, Serialize};

/// A conversion a game can preview and perform with the same quantities.
/// Repeated entries add up. Products cannot supply their own ingredients.
pub trait Recipe {
    /// The kind of supply in the stockpile.
    type Kind;

    /// What making one batch consumes.
    fn ingredients(&self) -> &[(Self::Kind, u64)];

    /// What making one batch produces.
    fn products(&self) -> &[(Self::Kind, u64)];
}

/// One offer from the perspective of the stockpile accepting it.
pub trait TradeOffer {
    /// The supply type shared by both sides.
    type Kind;
    /// What the caller pays.
    fn give(&self) -> &[(Self::Kind, u64)];
    /// What the caller gets from the other side.
    fn receive(&self) -> &[(Self::Kind, u64)];
}

/// Additional units each side needs before trading, ordered by kind.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TradeShortages<K> {
    /// What the caller still needs to pay.
    pub caller: Vec<(K, u64)>,
    /// What the other side still needs to supply.
    pub other: Vec<(K, u64)>,
}

type Changes<'a, K> = BTreeMap<&'a K, Change>;

/// What one container holds, with a separate limit for each kind `K`.
///
/// Changes happen immediately. Each operation either succeeds in full or
/// leaves all containers unchanged. Even a change of zero requires a listed kind.
#[derive(Component, Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "multiplayer", derive(Serialize), serde(transparent))]
pub struct Stockpile<K> {
    bins: BTreeMap<K, Bin>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "multiplayer", derive(Serialize, Deserialize))]
struct Bin {
    amount: u64,
    limit: u64,
}

#[cfg(feature = "multiplayer")]
impl<'de, K: Ord + Deserialize<'de>> Deserialize<'de> for Stockpile<K> {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let bins = BTreeMap::<K, Bin>::deserialize(deserializer)?;
        if bins.values().any(|bin| bin.amount > bin.limit) {
            return Err(serde::de::Error::custom("stock exceeds its limit"));
        }
        Ok(Self { bins })
    }
}

/// Why a stockpile could not be created or changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StockError<K> {
    /// The same kind was given two limits.
    Duplicate(K),
    /// The container doesn't accept this kind.
    Unsupported(K),
    /// There isn't enough to take.
    Shortage {
        /// What the game needs.
        kind: K,
        /// How many units it needs.
        needed: u64,
        /// How many units there are.
        available: u64,
    },
    /// The new supplies won't fit.
    NoRoom {
        /// What the game wants to store.
        kind: K,
        /// How many units it wants to add.
        needed: u64,
        /// How many units would fit after taking any inputs.
        room: u64,
    },
    /// A total for this kind would exceed [`u64::MAX`].
    Overflow(K),
}

impl<K: fmt::Debug> fmt::Display for StockError<K> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Duplicate(kind) => write!(f, "duplicate limit for {kind:?}"),
            Self::Unsupported(kind) => write!(f, "cannot store {kind:?} here"),
            Self::Shortage { kind, needed, available } => write!(f, "need {needed} {kind:?}, have {available}"),
            Self::NoRoom { kind, needed, room } => write!(f, "need space for {needed} {kind:?}, room for {room}"),
            Self::Overflow(kind) => write!(f, "too many units of {kind:?} to count"),
        }
    }
}

impl<K: fmt::Debug> std::error::Error for StockError<K> {}

/// Which stockpile prevented an [exchange](Stockpile::exchange) and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExchangeError<K> {
    /// The stockpile on which the game called `exchange`.
    Caller(StockError<K>),
    /// The stockpile passed as the first argument.
    Other(StockError<K>),
}

impl<K: fmt::Debug> fmt::Display for ExchangeError<K> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Caller(error) => write!(f, "exchange failed for this stockpile ({error})"),
            Self::Other(error) => write!(f, "exchange failed for the other stockpile ({error})"),
        }
    }
}

impl<K: fmt::Debug + 'static> std::error::Error for ExchangeError<K> {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        let (Self::Caller(error) | Self::Other(error)) = self;
        Some(error)
    }
}

#[derive(Default)]
struct Change {
    take: u64,
    add: u64,
    result: u64,
}

impl<K: Ord> Stockpile<K> {
    /// Start empty. Give each accepted kind exactly one limit.
    pub fn new(limits: impl IntoIterator<Item = (K, u64)>) -> Result<Self, StockError<K>> {
        let mut bins = BTreeMap::new();
        for (kind, limit) in limits {
            if bins.contains_key(&kind) {
                return Err(StockError::Duplicate(kind));
            }
            bins.insert(kind, Bin { amount: 0, limit });
        }
        Ok(Self { bins })
    }

    /// Units on hand, or zero for an unlisted kind.
    pub fn amount(&self, kind: K) -> u64 {
        self.bins.get(&kind).map_or(0, |bin| bin.amount)
    }

    /// Units that still fit, or zero for an unlisted kind.
    pub fn room(&self, kind: K) -> u64 {
        self.bins.get(&kind).map_or(0, |bin| bin.limit - bin.amount)
    }

    /// Add exactly this many units if they fit.
    pub fn add(&mut self, kind: K, units: u64) -> Result<(), StockError<K>> {
        let Some(bin) = self.bins.get_mut(&kind) else { return Err(StockError::Unsupported(kind)) };
        bin.amount = bin.after(kind, 0, units)?;
        Ok(())
    }

    /// Use up exactly this many units if available.
    pub fn take(&mut self, kind: K, units: u64) -> Result<(), StockError<K>> {
        let Some(bin) = self.bins.get_mut(&kind) else { return Err(StockError::Unsupported(kind)) };
        bin.amount = bin.after(kind, units, 0)?;
        Ok(())
    }

    /// Move exactly this many units. Check both containers before changing either.
    pub fn transfer(&mut self, destination: &mut Self, kind: K, units: u64) -> Result<(), StockError<K>> {
        let Some(source) = self.bins.get_mut(&kind) else { return Err(StockError::Unsupported(kind)) };
        if source.amount < units {
            return Err(StockError::Shortage { kind, needed: units, available: source.amount });
        }
        destination.add(kind, units)?;
        source.amount -= units;
        Ok(())
    }

    /// Whether one batch can be made now, including space for all products.
    pub fn can_craft(&self, recipe: &impl Recipe<Kind = K>) -> bool
    where
        K: Clone,
    {
        self.prepare(recipe.ingredients(), recipe.products()).is_ok()
    }

    /// Missing ingredient quantities for one batch, ordered by kind. An
    /// unlisted ingredient or an overflowing total is an error. This ignores
    /// products, so check [`Self::can_craft`] for enough storage as well.
    pub fn missing(&self, recipe: &impl Recipe<Kind = K>) -> Result<Vec<(K, u64)>, StockError<K>>
    where
        K: Clone,
    {
        self.shortages(recipe.ingredients())
    }

    fn shortages(&self, inputs: &[(K, u64)]) -> Result<Vec<(K, u64)>, StockError<K>>
    where
        K: Clone,
    {
        let mut missing = Vec::new();
        for (kind, change) in Self::totals(inputs, &[])? {
            let bin = self.bins.get(kind).ok_or_else(|| StockError::Unsupported(kind.clone()))?;
            if change.take > bin.amount {
                missing.push((kind.clone(), change.take - bin.amount));
            }
        }
        Ok(missing)
    }

    /// Make one batch, checking the current stock again. Failure changes nothing.
    pub fn craft(&mut self, recipe: &impl Recipe<Kind = K>) -> Result<(), StockError<K>>
    where
        K: Clone,
    {
        self.convert(recipe.ingredients(), recipe.products())
    }

    /// Turn inputs into outputs in this container. Repeated entries add up.
    /// All inputs must be present before any output is made. Space freed
    /// by the inputs can hold outputs of the same kind.
    pub fn convert(&mut self, inputs: &[(K, u64)], outputs: &[(K, u64)]) -> Result<(), StockError<K>>
    where
        K: Clone,
    {
        let changes = self.prepare(inputs, outputs)?;
        self.apply(changes);
        Ok(())
    }

    /// Check both sides, including storage limits, without moving any supplies.
    pub fn can_trade(&self, other: &Self, offer: &impl TradeOffer<Kind = K>) -> bool
    where
        K: Clone,
    {
        self.prepare_exchange(other, offer.give(), offer.receive()).is_ok()
    }

    /// List shortages on both sides, combining repeated entries. This checks
    /// payments only. Use [`Self::can_trade`] to check receiving space too.
    pub fn missing_for_trade(
        &self,
        other: &Self,
        offer: &impl TradeOffer<Kind = K>,
    ) -> Result<TradeShortages<K>, ExchangeError<K>>
    where
        K: Clone,
    {
        Ok(TradeShortages {
            caller: self.shortages(offer.give()).map_err(ExchangeError::Caller)?,
            other: other.shortages(offer.receive()).map_err(ExchangeError::Other)?,
        })
    }

    /// Recheck the offer and exchange supplies atomically.
    pub fn trade(&mut self, other: &mut Self, offer: &impl TradeOffer<Kind = K>) -> Result<(), ExchangeError<K>>
    where
        K: Clone,
    {
        self.exchange(other, offer.give(), offer.receive())
    }

    /// Trade the supplies in `give` for those in `receive` with another stockpile.
    ///
    /// Repeated entries add up. Each side must already have what it gives
    /// and have room for what it receives after giving. Either list can be empty.
    /// On failure, both stockpiles stay unchanged. [`ExchangeError`] reports
    /// which side failed, checking this stockpile first.
    ///
    /// ```
    /// use soapbox::prelude::*;
    ///
    /// let mut crew = Stockpile::new([("scrap", 3), ("kit", 1)])?;
    /// let mut station = Stockpile::new([("scrap", 12), ("kit", 2)])?;
    /// crew.add("scrap", 3)?;
    /// station.add("kit", 1)?;
    /// crew.exchange(&mut station, &[("scrap", 3)], &[("kit", 1)])?;
    /// assert_eq!((crew.amount("kit"), station.amount("scrap")), (1, 3));
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn exchange(
        &mut self,
        other: &mut Self,
        give: &[(K, u64)],
        receive: &[(K, u64)],
    ) -> Result<(), ExchangeError<K>>
    where
        K: Clone,
    {
        let (mine, theirs) = self.prepare_exchange(other, give, receive)?;
        self.apply(mine);
        other.apply(theirs);
        Ok(())
    }

    fn prepare_exchange<'a>(
        &self,
        other: &Self,
        give: &'a [(K, u64)],
        receive: &'a [(K, u64)],
    ) -> Result<(Changes<'a, K>, Changes<'a, K>), ExchangeError<K>>
    where
        K: Clone,
    {
        let mine = self.prepare(give, receive).map_err(ExchangeError::Caller)?;
        let theirs = other.prepare(receive, give).map_err(ExchangeError::Other)?;
        Ok((mine, theirs))
    }

    // Borrow the recipe's keys so a trade only needs space for the kinds involved.
    fn totals<'a>(inputs: &'a [(K, u64)], outputs: &'a [(K, u64)]) -> Result<Changes<'a, K>, StockError<K>>
    where
        K: Clone,
    {
        let mut changes = BTreeMap::<&K, Change>::new();
        for (kind, units) in inputs {
            let take = &mut changes.entry(kind).or_default().take;
            *take = take.checked_add(*units).ok_or_else(|| StockError::Overflow(kind.clone()))?;
        }
        for (kind, units) in outputs {
            let add = &mut changes.entry(kind).or_default().add;
            *add = add.checked_add(*units).ok_or_else(|| StockError::Overflow(kind.clone()))?;
        }
        Ok(changes)
    }

    fn prepare<'a>(&self, inputs: &'a [(K, u64)], outputs: &'a [(K, u64)]) -> Result<Changes<'a, K>, StockError<K>>
    where
        K: Clone,
    {
        let mut changes = Self::totals(inputs, outputs)?;
        for (&kind, change) in &mut changes {
            let bin = self.bins.get(kind).ok_or_else(|| StockError::Unsupported(kind.clone()))?;
            change.result = bin.after(kind.clone(), change.take, change.add)?;
        }
        Ok(changes)
    }

    fn apply(&mut self, changes: BTreeMap<&K, Change>) {
        for (kind, change) in changes {
            self.bins.get_mut(kind).unwrap().amount = change.result;
        }
    }
}

impl Bin {
    fn after<K>(&self, kind: K, take: u64, add: u64) -> Result<u64, StockError<K>> {
        let Some(left) = self.amount.checked_sub(take) else {
            return Err(StockError::Shortage { kind, needed: take, available: self.amount });
        };
        let Some(total) = left.checked_add(add) else { return Err(StockError::Overflow(kind)) };
        if total > self.limit {
            return Err(StockError::NoRoom { kind, needed: add, room: self.limit - left });
        }
        Ok(total)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use StockError::*;

    struct Offer;
    impl TradeOffer for Offer {
        type Kind = &'static str;
        fn give(&self) -> &[(Self::Kind, u64)] {
            &[("ore", 1), ("ore", 2)]
        }
        fn receive(&self) -> &[(Self::Kind, u64)] {
            &[("kit", 1)]
        }
    }

    #[test]
    fn preview_counts_both_shortages_and_a_stale_trade_never_takes_payment() {
        let mut buyer = Stockpile::new([("ore", 3), ("kit", 1)]).unwrap();
        let mut shop = buyer.clone();
        buyer.add("ore", 1).unwrap();
        assert_eq!(
            buyer.missing_for_trade(&shop, &Offer),
            Ok(TradeShortages { caller: vec![("ore", 2)], other: vec![("kit", 1)] })
        );
        assert!(!buyer.can_trade(&shop, &Offer));
        buyer.add("ore", 2).unwrap();
        shop.add("kit", 1).unwrap();
        assert!(buyer.can_trade(&shop, &Offer));
        shop.add("ore", 1).unwrap();
        assert!(!buyer.can_trade(&shop, &Offer));
        let before = (buyer.clone(), shop.clone());
        assert_eq!(
            buyer.trade(&mut shop, &Offer),
            Err(ExchangeError::Other(NoRoom { kind: "ore", needed: 3, room: 2 }))
        );
        assert_eq!((&buyer, &shop), (&before.0, &before.1));
        shop.take("ore", 1).unwrap();
        buyer.trade(&mut shop, &Offer).unwrap();
        assert_eq!((buyer.amount("ore"), buyer.amount("kit")), (0, 1));
        assert_eq!((shop.amount("ore"), shop.amount("kit")), (3, 0));
    }

    struct Kit;

    impl Recipe for Kit {
        type Kind = &'static str;

        fn ingredients(&self) -> &[(Self::Kind, u64)] {
            &[("ore", 1), ("fuel", 2), ("ore", 2)]
        }

        fn products(&self) -> &[(Self::Kind, u64)] {
            &[("kit", 1)]
        }
    }

    #[test]
    fn a_recipe_totals_shortages_and_checks_product_space_again_when_crafting() {
        let mut stock = Stockpile::new([("ore", 3), ("fuel", 2), ("kit", 1)]).unwrap();
        stock.add("ore", 1).unwrap();
        assert_eq!(stock.missing(&Kit), Ok(vec![("fuel", 2), ("ore", 2)]));
        assert!(!stock.can_craft(&Kit));
        stock.add("ore", 2).unwrap();
        stock.add("fuel", 2).unwrap();
        assert!(stock.can_craft(&Kit));
        stock.add("kit", 1).unwrap();
        let before = stock.clone();
        assert_eq!(stock.missing(&Kit), Ok(vec![]));
        assert!(!stock.can_craft(&Kit));
        assert_eq!(stock.craft(&Kit), Err(NoRoom { kind: "kit", needed: 1, room: 0 }));
        assert_eq!(stock, before);
        stock.take("kit", 1).unwrap();
        stock.craft(&Kit).unwrap();
        assert_eq!((stock.amount("ore"), stock.amount("fuel"), stock.amount("kit")), (0, 0, 1));
        assert_eq!(tank(2).missing(&Kit), Err(Unsupported("ore")));
    }

    #[test]
    fn unlisted_kinds_and_zero_limits_are_distinct() {
        assert_eq!(Stockpile::new([("ore", 1), ("ore", 1)]), Err(Duplicate("ore")));
        let mut stock = Stockpile::new([("ore", 0)]).unwrap();
        assert_eq!((stock.amount("ice"), stock.room("ice")), (0, 0));
        assert_eq!(stock.add("ice", 0), Err(Unsupported("ice")));
        assert_eq!(stock.take("ice", 0), Err(Unsupported("ice")));
        assert_eq!(stock.convert(&[], &[("ice", 0)]), Err(Unsupported("ice")));
        stock.add("ore", 0).unwrap();
        stock.take("ore", 0).unwrap();
        assert_eq!(stock.add("ore", 1), Err(NoRoom { kind: "ore", needed: 1, room: 0 }));
    }

    fn tank(fuel: u64) -> Stockpile<&'static str> {
        let mut tank = Stockpile::new([("fuel", 4)]).unwrap();
        tank.add("fuel", fuel).unwrap();
        tank
    }

    #[cfg(feature = "multiplayer")]
    #[test]
    fn received_stock_can_be_full_but_cannot_exceed_its_limit() {
        use serde::de::value::{Error, MapDeserializer};

        let receive = |amount| {
            let bin = MapDeserializer::<_, Error>::new([("amount", amount), ("limit", 4_u64)].into_iter());
            Stockpile::<String>::deserialize(MapDeserializer::new([("fuel", bin)].into_iter()))
        };
        assert_eq!(receive(4).unwrap().amount("fuel".into()), 4);
        assert!(receive(5).is_err());
    }

    #[test]
    fn a_transfer_moves_the_whole_amount_or_nothing() {
        for from in 0..=4 {
            for to in 0..=4 {
                for units in 0..=5 {
                    let (mut a, mut b) = (tank(from), tank(to));
                    let result = a.transfer(&mut b, "fuel", units);
                    if units > from {
                        assert_eq!(result, Err(Shortage { kind: "fuel", needed: units, available: from }));
                    } else if to + units > 4 {
                        assert_eq!(result, Err(NoRoom { kind: "fuel", needed: units, room: 4 - to }));
                    } else {
                        result.unwrap();
                        assert_eq!((a, b), (tank(from - units), tank(to + units)));
                        continue;
                    }
                    assert_eq!((a, b), (tank(from), tank(to)));
                }
            }
        }
        let (mut full, mut empty) = (tank(4), Stockpile::new([]).unwrap());
        assert_eq!(full.transfer(&mut empty, "fuel", 1), Err(Unsupported("fuel")));
        assert_eq!(empty.transfer(&mut full, "fuel", 0), Err(Unsupported("fuel")));
        assert_eq!(full, tank(4));
    }

    #[test]
    fn outputs_can_use_freed_space_but_cannot_supply_inputs() {
        let mut stock = tank(3);
        assert_eq!((stock.amount("fuel"), stock.room("fuel")), (3, 1));
        stock.convert(&[("fuel", 1), ("fuel", 2)], &[("fuel", 2), ("fuel", 2)]).unwrap();
        assert_eq!(stock, tank(4));
        assert_eq!(
            stock.convert(&[("fuel", 3), ("fuel", 2)], &[("fuel", 1)]),
            Err(Shortage { kind: "fuel", needed: 5, available: 4 })
        );
        assert_eq!(
            stock.convert(&[("fuel", 1)], &[("fuel", 1), ("fuel", 1)]),
            Err(NoRoom { kind: "fuel", needed: 2, room: 1 })
        );
        assert_eq!(stock, tank(4));
    }

    #[test]
    fn a_failed_recipe_leaves_every_kind_untouched() {
        let mut stock = Stockpile::new([("a", 4), ("b", 1), ("c", 0)]).unwrap();
        stock.add("a", 3).unwrap();
        let before = stock.clone();
        assert_eq!(stock.convert(&[("a", 3)], &[("b", 1), ("c", 1)]), Err(NoRoom { kind: "c", needed: 1, room: 0 }));
        assert_eq!(stock, before);
        assert_eq!(stock.convert(&[("a", 1), ("z", 1)], &[]), Err(Unsupported("z")));
        assert_eq!(stock, before);
        assert_eq!(stock.take("a", 4), Err(Shortage { kind: "a", needed: 4, available: 3 }));
        assert_eq!(stock.take("a", 4).unwrap_err().to_string(), "need 4 \"a\", have 3");
        assert_eq!(stock, before);
    }

    #[test]
    fn totals_never_wrap() {
        let mut stock = Stockpile::new([(1, u64::MAX)]).unwrap();
        stock.add(1, u64::MAX).unwrap();
        let too_many = [(1, u64::MAX), (1, 1)];
        assert_eq!(stock.add(1, 1), Err(Overflow(1)));
        assert_eq!(stock.convert(&too_many, &[]), Err(Overflow(1)));
        assert_eq!(stock.convert(&[(1, u64::MAX)], &too_many), Err(Overflow(1)));
        assert_eq!(stock.amount(1), u64::MAX);
        stock.take(1, u64::MAX).unwrap();
        assert_eq!(stock.room(1), u64::MAX);
    }

    #[test]
    fn a_trade_moves_each_kind_in_full_and_conserves_the_total() {
        let limits = [("gold", u64::MAX), ("tokens", 10), ("scrap", 12), ("kits", 2)];
        let mut buyer = Stockpile::new(limits).unwrap();
        let mut shop = Stockpile::new(limits).unwrap();
        buyer.add("gold", u64::MAX).unwrap();
        buyer.add("tokens", 3).unwrap();
        shop.add("gold", 1).unwrap();
        shop.add("kits", 2).unwrap();
        shop.add("scrap", 4).unwrap();

        let totals = |a: &Stockpile<&str>, b: &Stockpile<&str>| {
            limits.map(|(kind, _)| u128::from(a.amount(kind)) + u128::from(b.amount(kind)))
        };
        let before = totals(&buyer, &shop);
        let price = [("gold", 2), ("tokens", 3), ("gold", 5)];
        let goods = [("kits", 1), ("scrap", 3), ("kits", 1)];
        buyer.exchange(&mut shop, &price, &goods).unwrap();
        assert_eq!(limits.map(|(kind, _)| buyer.amount(kind)), [u64::MAX - 7, 0, 3, 2]);
        assert_eq!(totals(&buyer, &shop), before);

        buyer.exchange(&mut shop, &[], &[("scrap", 1)]).unwrap();
        assert_eq!(buyer.amount("scrap"), 4);
        assert_eq!(shop.amount("scrap"), 0);
        assert_eq!(totals(&buyer, &shop), before);
        let unchanged = (buyer.clone(), shop.clone());
        buyer.exchange(&mut shop, &[], &[]).unwrap();
        assert_eq!((buyer, shop), unchanged);
    }

    #[test]
    fn both_sides_need_their_inputs_even_when_trading_the_same_kind() {
        for a in 0..=4 {
            for b in 0..=4 {
                for give in 0..=5 {
                    for receive in 0..=5 {
                        let (mut caller, mut other) = (tank(a), tank(b));
                        let result = caller.exchange(&mut other, &[("fuel", give)], &[("fuel", receive)]);
                        let fits = give <= a && receive <= b && a + receive <= 4 + give && b + give <= 4 + receive;
                        assert_eq!(result.is_ok(), fits, "{a} gives {give}, {b} gives {receive}");
                        let expected = if fits {
                            (tank(a + receive - give), tank(b + give - receive))
                        } else {
                            (tank(a), tank(b))
                        };
                        assert_eq!((caller, other), expected);
                    }
                }
            }
        }
    }

    #[test]
    fn rejected_trades_name_the_stockpile_and_leave_both_unchanged() {
        use ExchangeError::{Caller, Other};
        use std::error::Error;

        let mut a = Stockpile::new([("gold", u64::MAX), ("kit", 2), ("ore", 1)]).unwrap();
        let mut b = Stockpile::new([("gold", u64::MAX), ("kit", 2)]).unwrap();
        a.add("gold", 7).unwrap();
        b.add("gold", u64::MAX).unwrap();
        b.add("kit", 1).unwrap();
        let before = (a.clone(), b.clone());
        let mut reject = |give: &[(&'static str, u64)], receive: &[(&'static str, u64)], expected| {
            let error = a.exchange(&mut b, give, receive).unwrap_err();
            assert_eq!(error, expected);
            let (Caller(cause) | Other(cause)) = &error;
            assert_eq!(error.source().unwrap().downcast_ref::<StockError<&str>>(), Some(cause));
            assert!(error.to_string().contains(&cause.to_string()));
            assert_eq!((&a, &b), (&before.0, &before.1));
        };
        reject(&[("gold", 8)], &[("kit", 1)], Caller(Shortage { kind: "gold", needed: 8, available: 7 }));
        reject(&[("gold", 7)], &[("kit", 1)], Other(Overflow("gold")));
        reject(&[], &[("gold", u64::MAX)], Caller(Overflow("gold")));
        reject(&[], &[("kit", 2)], Other(Shortage { kind: "kit", needed: 2, available: 1 }));
        reject(&[], &[("kit", 3)], Caller(NoRoom { kind: "kit", needed: 3, room: 2 }));
        reject(&[], &[("ore", 0)], Other(Unsupported("ore")));
        reject(&[("ice", 0)], &[], Caller(Unsupported("ice")));
        reject(&[("gold", u64::MAX), ("gold", 1)], &[], Caller(Overflow("gold")));
    }

    #[test]
    fn a_full_till_prevents_delivery_even_if_the_buyer_has_room() {
        let mut buyer = Stockpile::new([("coin", 7), ("kit", 1)]).unwrap();
        let mut shop = Stockpile::new([("coin", 6), ("kit", 1)]).unwrap();
        buyer.add("coin", 7).unwrap();
        shop.add("kit", 1).unwrap();
        let before = (buyer.clone(), shop.clone());
        let sale = buyer.exchange(&mut shop, &[("coin", 7)], &[("kit", 1)]);
        assert_eq!(sale, Err(ExchangeError::Other(NoRoom { kind: "coin", needed: 7, room: 6 })));
        assert_eq!((buyer, shop), before);
    }
}
