//! Fixed slots for stacks of interchangeable units. Put an [`Inventory`] on a
//! player, chest or carried container. Run changes in FixedUpdate on the copy
//! in charge. Games decide who may open a container.
//!
//! ```
//! use soapbox::prelude::*;
//! #[derive(Clone, PartialEq, Eq)]
//! struct Arrow;
//! impl Stackable for Arrow {
//!     fn max_stack(&self) -> u32 { 20 }
//! }
//! let mut quiver = Inventory::new(3);
//! quiver.insert(Arrow, 25)?;
//! quiver.split(0, 2, 4)?;
//! assert_eq!(quiver.at(0).unwrap().count(), 16);
//! # Ok::<(), InventoryError>(())
//! ```

mod catalog;
mod chest;
mod orders;
mod properties;
mod vendor;

use InventoryError::*;
use bevy::prelude::Component;
pub use catalog::ItemSpec;
pub use chest::LootContainer;
pub use orders::OrderIssue;
pub use properties::{Durable, InventoryFilter, SortableItem, Valuable, Weighable};
use serde::{Deserialize, Serialize};
pub use vendor::Offer;

/// Equal values must be interchangeable and have the same stable limit.
/// Include condition, quality or an object's unique ID in equality when it matters.
pub trait Stackable: Eq + Clone {
    /// How many fit together. Zero is treated as one.
    fn max_stack(&self) -> u32 {
        1
    }
}

/// A nonempty group in one slot.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ItemStack<T> {
    item: T,
    count: u32,
}

impl<T> ItemStack<T> {
    /// One representative of the group.
    pub fn item(&self) -> &T {
        &self.item
    }
    /// Recover the item and quantity after taking a stack.
    pub fn into_parts(self) -> (T, u32) {
        (self.item, self.count)
    }

    /// Number of units in the slot.
    pub fn count(&self) -> u32 {
        self.count
    }
}

impl<'de, T: Stackable + Deserialize<'de>> Deserialize<'de> for ItemStack<T> {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(rename = "ItemStack")]
        struct Stored<T> {
            item: T,
            count: u32,
        }
        let Stored { item, count } = Stored::<T>::deserialize(d)?;
        if !(1..=item.max_stack().max(1)).contains(&count) {
            return Err(serde::de::Error::custom("invalid stack size"));
        }
        Ok(Self { item, count })
    }
}

/// Why a change failed. A rejected operation leaves both inventories intact.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum InventoryError {
    /// A slot is out of bounds.
    #[error("no such slot")]
    InvalidSlot,
    /// A slot cannot change.
    #[error("slot locked")]
    Locked,
    /// Nothing to move.
    #[error("empty source")]
    Empty,
    /// Zero units, more than available, or a split that would leave no units.
    #[error("invalid quantity")]
    Quantity,
    /// No space for the requested amount.
    #[error("not enough room")]
    Full,
    /// Wrong destination for this operation.
    #[error("incompatible slots")]
    Incompatible,
    /// A container filter rejected the proposed contents.
    #[error("inventory filter rejected the change")]
    Rejected,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(bound(deserialize = "T: Stackable + Deserialize<'de>"))]
struct Slot<T> {
    stack: Option<ItemStack<T>>,
    locked: bool,
}

/// A fixed number of slots. Locked slots keep their contents during every operation.
#[derive(Component, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(bound(deserialize = "T: Stackable + Deserialize<'de>"))]
pub struct Inventory<T> {
    slots: Vec<Slot<T>>,
}

impl<T: Stackable> Inventory<T> {
    /// Start with this many empty slots.
    pub fn new(capacity: usize) -> Self {
        Self { slots: vec![Slot { stack: None, locked: false }; capacity] }
    }

    /// Number of slots, including empty and locked ones.
    pub fn capacity(&self) -> usize {
        self.slots.len()
    }

    /// Contents at a physical index. Missing slots also return None.
    pub fn at(&self, index: usize) -> Option<&ItemStack<T>> {
        self.slots.get(index)?.stack.as_ref()
    }

    /// Occupied slots in physical order.
    pub fn stacks(&self) -> impl Iterator<Item = (usize, &ItemStack<T>)> {
        self.slots.iter().enumerate().filter_map(|(i, s)| Some((i, s.stack.as_ref()?)))
    }

    /// Whether a slot is unavailable, including out-of-range slots.
    pub fn locked(&self, index: usize) -> bool {
        self.slots.get(index).is_none_or(|s| s.locked)
    }

    /// Protect or release one slot.
    pub fn set_locked(&mut self, index: usize, locked: bool) -> Result<(), InventoryError> {
        self.slots.get_mut(index).ok_or(InvalidSlot)?.locked = locked;
        Ok(())
    }

    fn check(&self, index: usize) -> Result<(), InventoryError> {
        if self.slots.get(index).ok_or(InvalidSlot)?.locked {
            return Err(Locked);
        }
        Ok(())
    }

    fn source(&self, index: usize) -> Result<&ItemStack<T>, InventoryError> {
        self.check(index)?;
        self.at(index).ok_or(Empty)
    }

    /// How many more units fit across unlocked slots, capped at u32::MAX.
    pub fn room(&self, item: &T) -> u32 {
        let limit = item.max_stack().max(1);
        self.slots
            .iter()
            .filter(|s| !s.locked)
            .map(|s| match &s.stack {
                None => limit,
                Some(stack) if stack.item == *item => limit.saturating_sub(stack.count),
                _ => 0,
            })
            .fold(0, u32::saturating_add)
    }

    /// Add all units or none. Fill existing stacks first, then empty slots in order.
    pub fn insert(&mut self, item: T, count: u32) -> Result<(), InventoryError> {
        if count == 0 {
            return Err(Quantity);
        }
        if self.room(&item) < count {
            return Err(Full);
        }
        self.insert_partial(item, count);
        Ok(())
    }

    /// Add as many as fit and return the number accepted.
    pub fn insert_partial(&mut self, item: T, count: u32) -> u32 {
        let mut left = count;
        let limit = item.max_stack().max(1);
        for empty in [false, true] {
            for slot in &mut self.slots {
                if left == 0 {
                    return count;
                }
                if slot.locked || slot.stack.is_none() != empty {
                    continue;
                }
                let stack = slot.stack.get_or_insert_with(|| ItemStack { item: item.clone(), count: 0 });
                if stack.item == item {
                    let n = left.min(limit.saturating_sub(stack.count));
                    stack.count += n;
                    left -= n;
                }
            }
        }
        count - left
    }

    /// Units available across unlocked stacks.
    pub fn available(&self, item: &T) -> u64 {
        self.stacks().filter(|(i, s)| !self.locked(*i) && &s.item == item).map(|(_, s)| u64::from(s.count)).sum()
    }

    /// Spend an exact amount across unlocked stacks in slot order, or spend nothing.
    pub fn consume(&mut self, item: &T, mut count: u32) -> Result<(), InventoryError> {
        if count == 0 || self.available(item) < u64::from(count) {
            return Err(Quantity);
        }
        for slot in &mut self.slots {
            if !slot.locked
                && let Some(s) = &slot.stack
                && &s.item == item
            {
                let n = count.min(s.count);
                remove(&mut slot.stack, n);
                count -= n;
                if count == 0 {
                    break;
                }
            }
        }
        Ok(())
    }

    /// Remove exactly this many units from one slot.
    pub fn take(&mut self, index: usize, count: u32) -> Result<ItemStack<T>, InventoryError> {
        let stack = self.source(index)?;
        if count == 0 || count > stack.count {
            return Err(Quantity);
        }
        Ok(remove(&mut self.slots[index].stack, count))
    }

    /// Put part of a stack in an empty slot.
    pub fn split(&mut self, from: usize, to: usize, count: u32) -> Result<(), InventoryError> {
        self.check(to)?;
        if self.at(to).is_some() {
            return Err(Incompatible);
        }
        if count >= self.source(from)?.count {
            return Err(Quantity);
        }
        let stack = self.take(from, count)?;
        self.slots[to].stack = Some(stack);
        Ok(())
    }

    /// Fill another stack of the same item. Return the number moved.
    pub fn merge(&mut self, from: usize, to: usize) -> Result<u32, InventoryError> {
        let source = self.source(from)?;
        self.check(to)?;
        if from == to || self.at(to).is_none_or(|s| s.item != source.item) {
            return Err(Incompatible);
        }
        let [a, b] = self.slots.get_disjoint_mut([from, to]).unwrap();
        combine(&mut a.stack, b.stack.as_mut().unwrap())
    }

    /// Exchange two slots, including empty ones.
    pub fn swap(&mut self, from: usize, to: usize) -> Result<(), InventoryError> {
        self.check(from)?;
        self.check(to)?;
        self.slots.swap(from, to);
        Ok(())
    }

    /// Drop on another slot. Merge equal items, otherwise move or swap.
    pub fn move_slot(&mut self, from: usize, to: usize) -> Result<(), InventoryError> {
        self.source(from)?;
        self.check(to)?;
        let [a, b] = self.slots.get_disjoint_mut([from, to]).map_err(|_| Incompatible)?;
        drop_stack(a, b)
    }

    /// Drop on a specific slot in another inventory, including swaps.
    pub fn move_to(&mut self, from: usize, other: &mut Self, to: usize) -> Result<(), InventoryError> {
        self.source(from)?;
        other.check(to)?;
        drop_stack(&mut self.slots[from], &mut other.slots[to])
    }

    /// Move an exact amount to available space in another inventory.
    pub fn transfer(&mut self, from: usize, other: &mut Self, count: u32) -> Result<(), InventoryError> {
        let stack = self.source(from)?;
        if count == 0 || count > stack.count {
            return Err(Quantity);
        }
        other.insert(stack.item.clone(), count)?;
        remove(&mut self.slots[from].stack, count);
        Ok(())
    }

    /// Move as much of one stack as fits. Return the number moved.
    pub fn transfer_partial(&mut self, from: usize, other: &mut Self) -> Result<u32, InventoryError> {
        let stack = self.source(from)?;
        let count = stack.count.min(other.room(&stack.item));
        if count == 0 {
            return Err(Full);
        }
        self.transfer(from, other, count)?;
        Ok(count)
    }

    /// Fill earlier stacks from later ones and close gaps, skipping locked slots.
    pub fn compact(&mut self) {
        for i in 0..self.capacity() {
            if self.locked(i) {
                continue;
            }
            for j in 0..i {
                if self.at(i).is_none() {
                    break;
                }
                if !self.locked(j)
                    && (self.at(j).is_none() || self.at(i).map(ItemStack::item) == self.at(j).map(ItemStack::item))
                {
                    let _ = self.move_slot(i, j);
                }
            }
        }
    }

    /// Stably reorder unlocked stacks, leaving empty slots last. This changes physical indices.
    pub fn sort_by_key<K: Ord>(&mut self, mut key: impl FnMut(&T) -> K) {
        let mut stacks: Vec<_> = self.slots.iter_mut().filter(|s| !s.locked).filter_map(|s| s.stack.take()).collect();
        stacks.sort_by_key(|s| key(&s.item));
        let mut sorted = stacks.into_iter();
        for slot in self.slots.iter_mut().filter(|s| !s.locked) {
            slot.stack = sorted.next();
        }
    }
}

fn remove<T: Clone>(source: &mut Option<ItemStack<T>>, count: u32) -> ItemStack<T> {
    let stack = source.as_mut().unwrap();
    if count == stack.count {
        return source.take().unwrap();
    }
    stack.count -= count;
    ItemStack { item: stack.item.clone(), count }
}

fn combine<T: Stackable>(source: &mut Option<ItemStack<T>>, target: &mut ItemStack<T>) -> Result<u32, InventoryError> {
    let n = source.as_ref().unwrap().count.min(target.item.max_stack().max(1).saturating_sub(target.count));
    if n == 0 {
        return Err(Full);
    }
    remove(source, n);
    target.count += n;
    Ok(n)
}

fn drop_stack<T: Stackable>(a: &mut Slot<T>, b: &mut Slot<T>) -> Result<(), InventoryError> {
    if let Some(target) = &mut b.stack
        && a.stack.as_ref().unwrap().item == target.item
    {
        combine(&mut a.stack, target)?;
    } else {
        std::mem::swap(&mut a.stack, &mut b.stack);
    }
    Ok(())
}
