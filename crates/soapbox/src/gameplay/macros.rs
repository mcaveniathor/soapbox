//! Short implementations for components that store a trait's data directly.

/// Implement [`PlayerOwned`](crate::gameplay::PlayerOwned) with a `usize` field.
/// For example, `player_owned!(Fighter, slot);`.
#[macro_export]
macro_rules! player_owned {
    ($ty:ty, $field:tt $(,)?) => {
        impl $crate::gameplay::PlayerOwned for $ty {
            fn player_slot(&self) -> usize {
                self.$field
            }
        }
    };
}

/// Read [`MovementInput`](crate::gameplay::MovementInput) from a vector field.
/// For example, `movement_input!(Walk, 0, Vec2);` reads a tuple field.
#[macro_export]
macro_rules! movement_input {
    ($ty:ty, $field:tt, $direction:ty $(,)?) => {
        impl $crate::gameplay::MovementInput for $ty {
            type Direction = $direction;
            fn direction(&self) -> Self::Direction {
                self.$field
            }
        }
    };
}

/// Implement [`HasLifetime`](crate::gameplay::HasLifetime) with a `u32` tick counter.
/// For example, `lifetime!(Boost, ticks);`.
#[macro_export]
macro_rules! lifetime {
    ($ty:ty, $field:tt $(,)?) => {
        impl $crate::gameplay::HasLifetime for $ty {
            fn ticks_left(&self) -> u32 {
                self.$field
            }
            fn set_ticks_left(&mut self, ticks: u32) {
                self.$field = ticks;
            }
        }
    };
}

/// Implement [`HasCooldown`](crate::gameplay::HasCooldown) with a `u32` counter
/// and a constant duration in ticks. For example, `cooldown!(Pickup, wait, 8 * 64);`.
#[macro_export]
macro_rules! cooldown {
    ($ty:ty, $field:tt, $duration:expr $(,)?) => {
        impl $crate::gameplay::HasCooldown for $ty {
            fn remaining(&self) -> u32 {
                self.$field
            }
            fn set_remaining(&mut self, ticks: u32) {
                self.$field = ticks;
            }
            fn duration(&self) -> u32 {
                const { $duration }
            }
        }
    };
}

/// Implement [`HasCharges`](crate::gameplay::HasCharges) with a `u32` field.
/// Writes through the trait clamp to the constant capacity. For example, `charges!(Shield, cells, 2);`.
#[macro_export]
macro_rules! charges {
    ($ty:ty, $field:tt, $capacity:expr $(,)?) => {
        impl $crate::gameplay::HasCharges for $ty {
            fn charges(&self) -> u32 {
                self.$field
            }
            fn capacity(&self) -> u32 {
                const { $capacity }
            }
            fn set_charges(&mut self, value: u32) {
                self.$field = value.min(<Self as $crate::gameplay::HasCharges>::capacity(self));
            }
        }
    };
}

/// Register cues in order on every copy. For example, `cues!(app; Shot, Hit);`.
/// Use the same list for the host, guests and dedicated server.
#[macro_export]
macro_rules! cues {
    ($app:ident; $($cue:ty),+ $(,)?) => {{
        use $crate::cues::AppCueExt as _;
        $($app.add_cue::<$cue>();)+
    }};
}

/// Define a fixed [`LootTable`](crate::gameplay::LootTable) in draw order.
/// The default is one weighted draw with replacement.
///
/// ```
/// use soapbox::prelude::*;
/// loot_table! {
///     Chest: char {
///         rolls: 2, with_replacement: false,
///         entries: guaranteed('c', 2..=3),
///         weighted('a', 4, 1..=1),
///         weighted('b', 1, 1..=2),
///     }
/// }
/// assert_eq!(roll_loot(&Chest, &mut Rng::new(5)).len(), 3);
/// ```
#[macro_export]
macro_rules! loot_table {
    ($(#[$attr:meta])* $vis:vis $name:ident: $item:ty {
        $(rolls: $n:expr,)? $(with_replacement: $replace:expr,)? entries:
        $($kind:ident($($arg:expr),+ $(,)?)),+ $(,)?
    }) => {
        $(#[$attr])* $vis struct $name;
        impl $crate::gameplay::LootTable for $name {
            type Item = $item;
            fn entries(&self) -> &[$crate::gameplay::LootEntry<$item>] {
                const ENTRIES: &[$crate::gameplay::LootEntry<$item>] = &[
                    $($crate::gameplay::LootEntry::$kind($($arg),+)),+
                ];
                ENTRIES
            }
            $(fn rolls(&self) -> u32 { $n })?
            $(fn with_replacement(&self) -> bool { $replace })?
        }
    };
}
