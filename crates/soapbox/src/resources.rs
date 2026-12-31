//! Supplies that a game stores, moves and uses up.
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

use std::collections::BTreeMap;
use std::fmt;

use bevy::prelude::Component;
#[cfg(feature = "multiplayer")]
use serde::{Deserialize, Serialize};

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

    /// Turn inputs into outputs in this container. Repeated entries add up.
    /// All inputs must be present before any output is made. Space freed
    /// by the inputs can hold outputs of the same kind.
    pub fn convert(&mut self, inputs: &[(K, u64)], outputs: &[(K, u64)]) -> Result<(), StockError<K>>
    where
        K: Clone,
    {
        #[derive(Default)]
        struct Change {
            take: u64,
            add: u64,
            result: u64,
        }

        let mut changes = BTreeMap::<&K, Change>::new();
        for (kind, units) in inputs {
            let take = &mut changes.entry(kind).or_default().take;
            *take = take.checked_add(*units).ok_or_else(|| StockError::Overflow(kind.clone()))?;
        }
        for (kind, units) in outputs {
            let add = &mut changes.entry(kind).or_default().add;
            *add = add.checked_add(*units).ok_or_else(|| StockError::Overflow(kind.clone()))?;
        }

        for (&kind, change) in &mut changes {
            let bin = self.bins.get(kind).ok_or_else(|| StockError::Unsupported(kind.clone()))?;
            change.result = bin.after(kind.clone(), change.take, change.add)?;
        }
        for (kind, change) in changes {
            self.bins.get_mut(kind).unwrap().amount = change.result;
        }
        Ok(())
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
}
