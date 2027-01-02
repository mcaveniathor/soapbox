//! Preview a manifest and spend several stacks in one transaction.
use super::{Inventory, InventoryError, Stackable};

/// First discrepancy in a delivery. Counts include only unlocked units.
#[derive(Debug, PartialEq, Eq)]
pub enum OrderIssue<T> {
    /// Empty order, zero quantity or overflowing total.
    Invalid,
    /// Item and additional units needed.
    Missing(T, u64),
    /// Item and surplus units to remove.
    Excess(T, u64),
}

impl<T: Stackable> Inventory<T> {
    /// Check an order, combining repeated lines. Exact orders reject unrelated
    /// goods too. Locked slots stay outside the shipment.
    pub fn check_order(&self, lines: &[(T, u32)], exact: bool) -> Result<(), OrderIssue<T>> {
        use OrderIssue::*;
        if lines.is_empty() || lines.iter().any(|(_, n)| *n == 0) {
            return Err(Invalid);
        }
        if exact {
            for (i, s) in self.stacks() {
                if !self.locked(i) && !lines.iter().any(|(t, _)| t == s.item()) {
                    return Err(Excess(s.item().clone(), self.available(s.item())));
                }
            }
        }
        for (item, _) in lines {
            let needed = lines
                .iter()
                .filter(|(t, _)| t == item)
                .try_fold(0u64, |sum, (_, n)| sum.checked_add(u64::from(*n)))
                .ok_or(Invalid)?;
            let have = self.available(item);
            if exact && have > needed {
                return Err(Excess(item.clone(), have - needed));
            }
            if have < needed {
                return Err(Missing(item.clone(), needed - have));
            }
        }
        Ok(())
    }

    /// Deliver all lines together or keep the entire shipment.
    pub fn fulfill(&mut self, lines: &[(T, u32)], exact: bool) -> Result<(), OrderIssue<T>> {
        self.check_order(lines, exact)?;
        for (item, n) in lines {
            self.consume(item, *n).expect("combined quantities checked");
        }
        Ok(())
    }

    /// Apply a stockpile recipe to unlocked slots. Each recipe line must fit in u32.
    #[cfg(feature = "resources")]
    pub fn craft(&mut self, recipe: &impl crate::resources::Recipe<Kind = T>) -> Result<(), InventoryError> {
        let lines = |entries: &[(T, u64)]| {
            entries
                .iter()
                .map(|(t, n)| Ok((t.clone(), u32::try_from(*n).map_err(|_| InventoryError::Quantity)?)))
                .collect::<Result<Vec<_>, InventoryError>>()
        };
        self.craft_batch(&lines(recipe.ingredients())?, &lines(recipe.products())?)
    }

    /// Consume ingredients before fitting products. Failure leaves every slot intact.
    /// Use inside Inventory::try_update to enforce a weight limit.
    pub fn craft_batch(&mut self, ingredients: &[(T, u32)], products: &[(T, u32)]) -> Result<(), InventoryError> {
        if ingredients.is_empty() || products.is_empty() {
            return Err(InventoryError::Quantity);
        }
        let mut next = self.clone();
        for (t, n) in ingredients {
            next.consume(t, *n)?;
        }
        for (t, n) in products {
            next.insert(t.clone(), *n)?;
        }
        *self = next;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[derive(Clone, Debug, PartialEq, Eq)]
    struct Part(u8);
    impl Stackable for Part {
        fn max_stack(&self) -> u32 {
            2
        }
    }
    #[test]
    fn repeated_lines_and_locked_slots_are_checked_before_spending() {
        let mut bag = Inventory::new(2);
        bag.insert(Part(1), 3).unwrap();
        bag.set_locked(1, true).unwrap();
        let lines = [(Part(1), 1), (Part(1), 2)];
        assert_eq!(bag.fulfill(&lines, true), Err(OrderIssue::Missing(Part(1), 1)));
        bag.set_locked(1, false).unwrap();
        bag.fulfill(&lines, true).unwrap();
        assert_eq!(bag.available(&Part(1)), 0);
    }
    #[test]
    fn crafting_reuses_freed_slots_and_rolls_back_full_output() {
        let mut bag = Inventory::new(1);
        bag.insert(Part(1), 2).unwrap();
        let cost = [(Part(1), 2)];
        assert_eq!(bag.craft_batch(&cost, &[(Part(2), 3)]), Err(InventoryError::Full));
        bag.craft_batch(&cost, &[(Part(2), 2)]).unwrap();
        assert_eq!(bag.available(&Part(2)), 2);
    }
}
