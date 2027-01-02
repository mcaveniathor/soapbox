use super::{Recipe, TradeOffer};

/// A fixed recipe. Use [`crate::recipes!`] to declare several together.
#[derive(Debug, Clone, Copy)]
pub struct StaticRecipe<K: 'static> {
    /// Supplies spent per batch.
    pub ingredients: &'static [(K, u64)],
    /// Supplies made per batch.
    pub products: &'static [(K, u64)],
}
impl<K> Recipe for StaticRecipe<K> {
    type Kind = K;
    fn ingredients(&self) -> &[(K, u64)] {
        self.ingredients
    }
    fn products(&self) -> &[(K, u64)] {
        self.products
    }
}

/// A fixed exchange from the buyer's perspective. See [`crate::trades!`].
#[derive(Debug, Clone, Copy)]
pub struct StaticTradeOffer<K: 'static> {
    /// What the buyer gives.
    pub give: &'static [(K, u64)],
    /// What the buyer gets.
    pub receive: &'static [(K, u64)],
}
impl<K> TradeOffer for StaticTradeOffer<K> {
    type Kind = K;
    fn give(&self) -> &[(K, u64)] {
        self.give
    }
    fn receive(&self) -> &[(K, u64)] {
        self.receive
    }
}

/// Declare [`StaticRecipe`] constants. Each batch spends the left side to produce the right.
///
/// ```
/// use soapbox::prelude::*;
/// recipes! { char { BOARDS: ['W' => 2] => ['B' => 3] } }
/// assert_eq!(BOARDS.products(), &[('B',3)]);
/// ```
#[macro_export]
macro_rules! recipes {
    ($kind:ty { $($(#[$attr:meta])* $vis:vis $name:ident:
        [$($in:expr => $cost:expr),* $(,)?] => [$($out:expr => $amount:expr),* $(,)?]),+ $(,)? }) => {
        $($(#[$attr])* $vis const $name: $crate::resources::StaticRecipe<$kind> = $crate::resources::StaticRecipe {
            ingredients: &[$(($in, $cost)),*], products: &[$(($out, $amount)),*],
        };)+
    };
}

/// Declare [`StaticTradeOffer`] constants. The left side pays for the right.
///
/// ```
/// use soapbox::prelude::*;
/// trades! { char { BUY: ['C' => 5] => ['B' => 1] } }
/// assert_eq!(BUY.give(), &[('C',5)]);
/// ```
#[macro_export]
macro_rules! trades {
    ($kind:ty { $($(#[$attr:meta])* $vis:vis $name:ident:
        [$($in:expr => $cost:expr),* $(,)?] => [$($out:expr => $amount:expr),* $(,)?]),+ $(,)? }) => {
        $($(#[$attr])* $vis const $name: $crate::resources::StaticTradeOffer<$kind> = $crate::resources::StaticTradeOffer {
            give: &[$(($in, $cost)),*], receive: &[$(($out, $amount)),*],
        };)+
    };
}
