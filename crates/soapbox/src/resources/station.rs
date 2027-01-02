use super::{Recipe, StockError, Stockpile};
use std::fmt;

/// A place that offers recipes and checks requirements such as power or tools.
/// Use the same station to preview recipes and check the final craft.
pub trait CraftingStation<K: Ord + Clone> {
    /// A fixed recipe or a game type whose ingredients vary.
    type Batch: Recipe<Kind = K>;

    /// Recipes in menu order. Keep indices stable between preview and use.
    fn recipes(&self) -> &[Self::Batch];

    /// Check requirements beyond ingredients and storage.
    fn allows(&self, _recipe: &Self::Batch) -> bool {
        true
    }

    /// Recipes that can finish now, with their original menu indices.
    fn craftable<'a>(&'a self, stock: &'a Stockpile<K>) -> impl Iterator<Item = (usize, &'a Self::Batch)> + 'a
    where
        K: 'a,
        Self: Sized,
    {
        self.recipes().iter().enumerate().filter(move |(_, r)| self.allows(r) && stock.can_craft(*r))
    }

    /// Recheck the selected recipe and station before spending anything.
    fn craft_at(&self, index: usize, stock: &mut Stockpile<K>) -> Result<(), CraftError<K>> {
        let recipe = self.recipes().get(index).ok_or(CraftError::Unknown)?;
        if !self.allows(recipe) {
            return Err(CraftError::Unavailable);
        }
        stock.craft(recipe).map_err(CraftError::Stock)
    }
}

/// Why a station left the stockpile unchanged.
#[derive(Debug, PartialEq, Eq, Clone)]
pub enum CraftError<K> {
    /// The station has no such recipe.
    Unknown,
    /// Station requirements are unmet.
    Unavailable,
    /// Missing ingredients or no space for the result.
    Stock(StockError<K>),
}

impl<K: fmt::Debug> fmt::Display for CraftError<K> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unknown => f.write_str("unknown recipe"),
            Self::Unavailable => f.write_str("station requirements unmet"),
            Self::Stock(e) => fmt::Display::fmt(e, f),
        }
    }
}
impl<K: fmt::Debug + 'static> std::error::Error for CraftError<K> {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Stock(e) => Some(e),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resources::StaticRecipe;

    crate::recipes! { char {
            LAMP: ['o' => 1] => ['l' => 1],
            WICK: ['t' => 1, 't' => 1] => ['w' => 1],
    } }
    struct Workshop(bool);
    impl CraftingStation<char> for Workshop {
        type Batch = StaticRecipe<char>;
        fn recipes(&self) -> &[Self::Batch] {
            &[LAMP, WICK]
        }
        fn allows(&self, _: &Self::Batch) -> bool {
            self.0
        }
    }
    #[test]
    fn preview_keeps_indices_and_crafting_rechecks_power_and_space() {
        let mut stock = Stockpile::new([('o', 1), ('l', 1), ('t', 4), ('w', 1)]).unwrap();
        stock.add('t', 4).unwrap();
        let indices: Vec<_> = Workshop(true).craftable(&stock).map(|(i, _)| i).collect();
        assert_eq!(indices, [1]);
        let off: &dyn CraftingStation<char, Batch = StaticRecipe<char>> = &Workshop(false);
        assert_eq!(off.craft_at(1, &mut stock), Err(CraftError::Unavailable));
        assert_eq!(Workshop(true).craft_at(2, &mut stock), Err(CraftError::Unknown));
        assert_eq!(stock.amount('t'), 4);
        Workshop(true).craft_at(1, &mut stock).unwrap();
        assert!(matches!(Workshop(true).craft_at(1, &mut stock), Err(CraftError::Stock(_))));
        assert_eq!(stock.amount('t'), 2);
    }
}
