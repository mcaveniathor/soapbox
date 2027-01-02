//! Finite shop stock. Games choose prices and when to replenish goods.
use super::{Inventory, InventoryError, Stackable};

/// One item for sale. Prices are per unit and expressed in whole coins.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer<T> {
    /// Item traded in either direction.
    pub item: T,
    /// Available units.
    pub stock: u32,
    /// Cost to the player.
    pub price: u64,
    /// What the player gets for selling one back.
    pub resale: u64,
}

impl<T: Stackable> Offer<T> {
    /// Add stock up to the target. Existing surplus stays available.
    pub fn restock(&mut self, units: u32, target: u32) {
        self.stock += units.min(target.saturating_sub(self.stock));
    }
    /// Buy for the player. Insufficient money rejects the transaction.
    pub fn buy(&mut self, bag: &mut Inventory<T>, coins: &mut u64, n: u32) -> Result<(), InventoryError> {
        let stock = self.stock.checked_sub(n).ok_or(InventoryError::Quantity)?;
        let balance = self
            .price
            .checked_mul(n.into())
            .and_then(|cost| coins.checked_sub(cost))
            .ok_or(InventoryError::Rejected)?;
        bag.insert(self.item.clone(), n)?;
        *coins = balance;
        self.stock = stock;
        Ok(())
    }
    /// Return unlocked goods for coins. No balances change on failure.
    pub fn sell(&mut self, bag: &mut Inventory<T>, coins: &mut u64, n: u32) -> Result<(), InventoryError> {
        let stock = self.stock.checked_add(n).ok_or(InventoryError::Quantity)?;
        let balance = self
            .resale
            .checked_mul(n.into())
            .and_then(|value| coins.checked_add(value))
            .ok_or(InventoryError::Rejected)?;
        bag.consume(&self.item, n)?;
        *coins = balance;
        self.stock = stock;
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[derive(Clone, Eq, PartialEq)]
    struct Map;
    impl Stackable for Map {}
    #[test]
    fn failed_purchases_leave_stock_and_cash_untouched() {
        let mut o = Offer { item: Map, stock: 2, price: 10, resale: 5 };
        let mut cash = 20;
        let mut bag = Inventory::new(1);
        assert_eq!(o.buy(&mut bag, &mut cash, 2), Err(InventoryError::Full));
        assert_eq!((cash, o.stock), (20, 2));
        o.buy(&mut bag, &mut cash, 1).unwrap();
        o.sell(&mut bag, &mut cash, 1).unwrap();
        assert_eq!((cash, o.stock), (15, 2));
    }
}
