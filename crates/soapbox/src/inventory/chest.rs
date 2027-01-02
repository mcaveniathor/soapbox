//! Shared loot with game-defined access and replenishment.
use super::{Inventory, InventoryError, Stackable};
use crate::{
    gameplay::{LootTable, roll_loot},
    rng::Rng,
};

/// A shared chest. Keep one instance on the host and apply requests in order.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(bound(deserialize = "T: Stackable + serde::Deserialize<'de>"))]
pub struct LootContainer<T> {
    contents: Inventory<T>,
}
impl<T: Stackable> LootContainer<T> {
    /// Create a chest with initial contents or an empty inventory.
    pub fn new(contents: Inventory<T>) -> Self {
        Self { contents }
    }
    /// Read the remaining stacks for prompts or a preview.
    pub fn contents(&self) -> &Inventory<T> {
        &self.contents
    }
    /// Refill only an empty chest. Returns false if there is loot left.
    /// Use a dedicated seed for each refill so a failed attempt can be retried.
    pub fn refill(&mut self, table: &impl LootTable<Item = T>, seed: u64) -> Result<bool, InventoryError> {
        if self.contents.stacks().next().is_some() {
            return Ok(false);
        }
        let mut next = self.contents.clone();
        for (item, n) in roll_loot(table, &mut Rng::new(seed)) {
            next.insert(item.clone(), n)?;
        }
        self.contents = next;
        Ok(true)
    }
    /// Check the game's access rule against the current stack before transferring.
    /// Compare the expected item here if the player acted on an older view.
    pub fn loot(
        &mut self,
        slot: usize,
        count: u32,
        bag: &mut Inventory<T>,
        allowed: impl FnOnce(&T) -> bool,
    ) -> Result<(), InventoryError> {
        let stack = self.contents.source(slot)?;
        if !allowed(stack.item()) {
            return Err(InventoryError::Rejected);
        }
        self.contents.transfer(slot, bag, count)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[derive(Clone, PartialEq, Eq)]
    struct Coin;
    impl Stackable for Coin {}
    #[test]
    fn only_one_allowed_guest_can_claim_the_last_coin() {
        let mut items = Inventory::new(1);
        items.insert(Coin, 1).unwrap();
        let mut chest = LootContainer::new(items);
        let mut bag = Inventory::new(2);
        assert_eq!(chest.loot(0, 1, &mut bag, |_| false), Err(InventoryError::Rejected));
        chest.loot(0, 1, &mut bag, |_| true).unwrap();
        assert_eq!(chest.loot(0, 1, &mut bag, |_| true), Err(InventoryError::Empty));
        assert_eq!(bag.available(&Coin), 1);
    }
}
