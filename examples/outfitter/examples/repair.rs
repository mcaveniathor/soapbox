//! Inspect and repair one pair of boots after an expedition.
//! Run with `cargo run -p outfitter --example repair`.
use soapbox::prelude::*;

#[derive(Clone, PartialEq, Eq)]
struct Boots {
    tread: u32,
}

impl Stackable for Boots {
    fn max_stack(&self) -> u32 {
        4
    }
}

impl Durable for Boots {
    fn durability(&self) -> u32 {
        self.tread
    }

    fn max_durability(&self) -> u32 {
        100
    }

    fn set_durability(&mut self, points: u32) {
        self.tread = points;
    }
}

fn main() -> Result<(), InventoryError> {
    let mut depot = Inventory::new(2);
    depot.insert(Boots { tread: 100 }, 3)?;

    // Only the pair that went on the expedition should wear out.
    depot.split(0, 1, 1)?;
    depot.wear(1, 65)?;
    let used = depot.at(1).unwrap().item();
    println!("Returned with {:.0}% tread.", used.condition() * 100.);
    assert_eq!(depot.merge(1, 0), Err(InventoryError::Incompatible));

    let restored = depot.repair(1, 100)?;
    depot.merge(1, 0)?;
    println!("Restored {restored} points. {} pairs ready.", depot.at(0).unwrap().count());
    Ok(())
}
