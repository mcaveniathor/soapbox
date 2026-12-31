/// An item that fits certain equipment slots. Use a game enum or numbered
/// places like the ones on a carrier.
pub trait Equippable {
    /// How the game names each slot.
    type Slot: Eq;

    /// Whether this item can go in this slot, regardless of its occupant.
    fn compatible_with(&self, slot: &Self::Slot) -> bool;
}

/// A view of slots in game-owned state. Store the slots with the player
/// so swapping also moves the item's ammo, upgrades and other state.
pub struct Equipment<'a, T: Equippable> {
    slots: &'a mut [(T::Slot, Option<T>)],
}

impl<'a, T: Equippable> Equipment<'a, T> {
    /// Borrow slots with distinct names and compatible occupants.
    /// Returns `None` for an invalid loadout.
    pub fn new(slots: &'a mut [(T::Slot, Option<T>)]) -> Option<Self> {
        for (i, (slot, item)) in slots.iter().enumerate() {
            if slots[..i].iter().any(|(key, _)| key == slot)
                || item.as_ref().is_some_and(|item| !item.compatible_with(slot))
            {
                return None;
            }
        }
        Some(Self { slots })
    }

    fn index(&self, slot: &T::Slot) -> Option<usize> {
        self.slots.iter().position(|(key, _)| key == slot)
    }

    /// The item in this slot, if any.
    pub fn at(&self, slot: T::Slot) -> Option<&T> {
        self.slots[self.index(&slot)?].1.as_ref()
    }

    /// Whether this slot exists, is empty and accepts the item.
    pub fn can_equip(&self, item: &T, slot: T::Slot) -> bool {
        self.index(&slot).is_some_and(|i| self.slots[i].1.is_none() && item.compatible_with(&slot))
    }

    /// Put an item in an empty slot. Return it intact on failure.
    pub fn equip(&mut self, item: T, slot: T::Slot) -> Result<(), T> {
        let Some(i) = self.index(&slot) else { return Err(item) };
        if self.slots[i].1.is_some() || !item.compatible_with(&slot) {
            return Err(item);
        }
        self.slots[i].1 = Some(item);
        Ok(())
    }

    /// Take an item out, leaving its slot empty.
    pub fn unequip(&mut self, slot: T::Slot) -> Option<T> {
        let i = self.index(&slot)?;
        self.slots[i].1.take()
    }

    /// Move or swap occupants. Both destinations must accept their new item.
    /// Returns false without changing either slot if the move is impossible.
    pub fn swap(&mut self, first: T::Slot, second: T::Slot) -> bool {
        let (Some(a), Some(b)) = (self.index(&first), self.index(&second)) else { return false };
        let Ok([(_, left), (_, right)]) = self.slots.get_disjoint_mut([a, b]) else { return false };
        if (left.is_none() && right.is_none())
            || left.as_ref().is_some_and(|item| !item.compatible_with(&second))
            || right.as_ref().is_some_and(|item| !item.compatible_with(&first))
        {
            return false;
        }
        std::mem::swap(left, right);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, PartialEq)]
    enum Gear {
        Helmet,
        Tool(u8),
    }
    impl Equippable for Gear {
        type Slot = u8;
        fn compatible_with(&self, slot: &u8) -> bool {
            matches!(self, Self::Tool(_)) || *slot == 0
        }
    }

    #[test]
    fn slot_checks_precede_changes_in_both_directions() {
        use Gear::*;
        assert!(Equipment::<Gear>::new(&mut [(0, None), (0, None)]).is_none());
        assert!(Equipment::new(&mut [(1, Some(Helmet))]).is_none());
        let mut slots = [(0, None), (1, None)];
        let mut gear = Equipment::new(&mut slots).unwrap();
        assert!(!gear.swap(0, 1));
        assert!(!gear.can_equip(&Helmet, 1));
        assert_eq!(gear.equip(Helmet, 1), Err(Helmet));
        assert_eq!(gear.equip(Tool(4), 2), Err(Tool(4)));
        assert!(gear.can_equip(&Helmet, 0));
        gear.equip(Helmet, 0).unwrap();
        assert!(!gear.can_equip(&Tool(5), 0));
        assert_eq!(gear.equip(Tool(5), 0), Err(Tool(5)));
        gear.equip(Tool(7), 1).unwrap();
        assert!(!gear.swap(1, 0));
        assert!(!gear.swap(0, 1));
        assert!(!gear.swap(0, 0));
        assert_eq!(gear.unequip(0), Some(Helmet));
        assert!(gear.swap(1, 0));
        assert_eq!(gear.at(0), Some(&Tool(7)));
        assert_eq!(gear.at(1), None);
        gear.equip(Tool(2), 1).unwrap();
        assert!(gear.swap(1, 0));
        assert_eq!(gear.unequip(0), Some(Tool(2)));
        assert_eq!(gear.unequip(1), Some(Tool(7)));
    }
}
