//! Optional rules for containers and the items inside them.

use super::{Inventory, InventoryError, ItemStack, Stackable};

/// Weight of one unit in the game's whole units, such as grams.
pub trait Weighable {
    /// Weight before multiplying by the stack count.
    fn weight(&self) -> u64;
}

/// Price of one unit in the game's smallest currency unit.
pub trait Valuable {
    /// Value before multiplying by the stack count.
    fn value(&self) -> u64;
}

impl<T: Weighable> ItemStack<T> {
    /// Combined weight without rounding.
    pub fn weight(&self) -> u128 {
        u128::from(self.item.weight()) * u128::from(self.count)
    }
}

impl<T: Valuable> ItemStack<T> {
    /// Combined value without rounding.
    pub fn value(&self) -> u128 {
        u128::from(self.item.value()) * u128::from(self.count)
    }
}

impl<T: Stackable + Weighable> Inventory<T> {
    /// Weight of everything carried, including locked slots.
    pub fn total_weight(&self) -> u128 {
        self.stacks().map(|(_, s)| s.weight()).fold(0, u128::saturating_add)
    }

    /// Fraction of the weight limit in use. Values above one indicate overload.
    /// At zero capacity this is zero for an empty load and infinity otherwise.
    pub fn encumbrance(&self, limit: u64) -> f32 {
        let weight = self.total_weight();
        if weight == 0 { 0. } else { weight as f32 / limit as f32 }
    }

    /// Units that fit under both the weight limit and the available slots.
    pub fn room_under(&self, item: &T, limit: u64) -> u32 {
        let Some(left) = u128::from(limit).checked_sub(self.total_weight()) else { return 0 };
        let by_weight = left.checked_div(u128::from(item.weight())).unwrap_or(u128::MAX);
        self.room(item).min(u32::try_from(by_weight).unwrap_or(u32::MAX))
    }
}

impl<T: Stackable + Valuable> Inventory<T> {
    /// Value of the entire inventory, including locked slots.
    pub fn total_value(&self) -> u128 {
        self.stacks().map(|(_, s)| s.value()).fold(0, u128::saturating_add)
    }
}

/// A reusable ordering for bags, shops and other views.
pub trait SortableItem {
    /// The game's preferred order, for example a pair of category and name.
    type Key: Ord;
    /// Smaller keys come first.
    fn sort_key(&self) -> Self::Key;
}

impl<T: Stackable + SortableItem> Inventory<T> {
    /// Reorder unlocked slots using the game's preferred order.
    pub fn sort(&mut self) {
        self.sort_by_key(SortableItem::sort_key);
    }
}

/// A rule for a container's proposed contents. Closures work as filters too.
/// Inspect the complete result to check weight or the occupants of specific slots.
pub trait InventoryFilter<T> {
    /// Compare the current and proposed contents. Return true to commit.
    fn accepts(&self, current: &Inventory<T>, bag: &Inventory<T>) -> bool;
}
impl<T, F: Fn(&Inventory<T>, &Inventory<T>) -> bool> InventoryFilter<T> for F {
    fn accepts(&self, current: &Inventory<T>, bag: &Inventory<T>) -> bool {
        self(current, bag)
    }
}

impl<T: Stackable> Inventory<T> {
    /// Try a change on a copy. Commit only if the operation and filter succeed.
    /// The filter applies to this operation only. Keep side effects outside the closure.
    pub fn try_update<R>(
        &mut self,
        filter: &impl InventoryFilter<T>,
        change: impl FnOnce(&mut Self) -> Result<R, InventoryError>,
    ) -> Result<R, InventoryError> {
        let mut next = self.clone();
        let result = change(&mut next)?;
        if !filter.accepts(self, &next) {
            return Err(InventoryError::Rejected);
        }
        *self = next;
        Ok(result)
    }

    /// Check both resulting containers before committing a swap or transfer.
    /// As with [`Self::try_update`], only the inventories are staged.
    pub fn try_exchange<R>(
        &mut self,
        other: &mut Self,
        here: &impl InventoryFilter<T>,
        there: &impl InventoryFilter<T>,
        change: impl FnOnce(&mut Self, &mut Self) -> Result<R, InventoryError>,
    ) -> Result<R, InventoryError> {
        let (mut a, mut b) = (self.clone(), other.clone());
        let result = change(&mut a, &mut b)?;
        if !here.accepts(self, &a) || !there.accepts(other, &b) {
            return Err(InventoryError::Rejected);
        }
        *self = a;
        *other = b;
        Ok(result)
    }
}

/// An object that wears out. Keep its condition in equality if it can stack.
pub trait Durable {
    /// Points left.
    fn durability(&self) -> u32;
    /// Points when new.
    fn max_durability(&self) -> u32;
    /// Store a value between zero and the maximum.
    fn set_durability(&mut self, points: u32);

    /// Whether no points remain.
    fn is_broken(&self) -> bool {
        self.durability() == 0
    }
    /// Fraction remaining, or zero when the maximum is zero.
    fn condition(&self) -> f32 {
        let max = self.max_durability();
        if max == 0 { 0. } else { self.durability().min(max) as f32 / max as f32 }
    }
    /// Lose up to this many points and return the amount lost.
    fn wear(&mut self, points: u32) -> u32 {
        let current = self.durability();
        let lost = current.min(points);
        self.set_durability(current - lost);
        lost
    }
    /// Restore up to this many points and return the amount restored.
    fn repair(&mut self, points: u32) -> u32 {
        let current = self.durability();
        let added = points.min(self.max_durability().saturating_sub(current));
        self.set_durability(current + added);
        added
    }
}

impl<T: Stackable + Durable> Inventory<T> {
    fn single_item(&mut self, index: usize) -> Result<&mut T, InventoryError> {
        if self.source(index)?.count != 1 {
            return Err(InventoryError::Quantity);
        }
        Ok(&mut self.slots[index].stack.as_mut().unwrap().item)
    }
    /// Wear one item. Split off a single unit first for a stack of several.
    pub fn wear(&mut self, index: usize, points: u32) -> Result<u32, InventoryError> {
        Ok(self.single_item(index)?.wear(points))
    }
    /// Repair a single item. Locked slots and stacks of several are untouched.
    pub fn repair(&mut self, index: usize, points: u32) -> Result<u32, InventoryError> {
        Ok(self.single_item(index)?.repair(points))
    }
}
