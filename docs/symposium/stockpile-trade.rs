use soapbox::prelude::*;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut crew = Stockpile::new([("coin", 10), ("kit", 1)])?;
    let mut shop = Stockpile::new([("coin", 20), ("kit", 4)])?;
    crew.add("coin", 10)?;
    crew.add("kit", 1)?;
    shop.add("kit", 2)?;

    let price = [("coin", 7)];
    let goods = [("kit", 1)];
    let before = (crew.clone(), shop.clone());
    let sale = crew.exchange(&mut shop, &price, &goods);
    assert!(matches!(sale, Err(ExchangeError::Caller(StockError::NoRoom { .. }))));
    assert_eq!((&crew, &shop), (&before.0, &before.1));

    crew.take("kit", 1)?;
    crew.exchange(&mut shop, &price, &goods)?;
    assert_eq!((crew.amount("coin"), crew.amount("kit")), (3, 1));
    assert_eq!((shop.amount("coin"), shop.amount("kit")), (7, 1));
    Ok(())
}
