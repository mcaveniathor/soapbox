//! Data shared by the rules and inventory panels.

/// Fixed details for an item kind defined by [`crate::items!`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ItemSpec {
    /// Short display name.
    pub label: &'static str,
    /// Maximum units per slot.
    pub stack: u32,
    /// Weight per unit. Defaults to zero.
    pub weight: u64,
    /// Price per unit. Defaults to zero.
    pub value: u64,
    /// Filter tab.
    pub category: &'static str,
    /// Longer description. Defaults to the label when omitted.
    pub tooltip: &'static str,
    /// Red, green and blue in sRGB.
    pub accent: [u8; 3],
}

impl ItemSpec {
    /// One item with a name and the default slot accent.
    pub const fn named(label: &'static str) -> Self {
        Self { label, weight: 0, value: 0, stack: 1, category: "", tooltip: "", accent: [102, 204, 189] }
    }
}

/// Declare a fieldless enum with [`Stackable`](crate::inventory::Stackable),
/// [`Weighable`](crate::inventory::Weighable), [`Valuable`](crate::inventory::Valuable)
/// and an `item_spec()` method. With `inventory-ui`, this also implements
/// `InventoryLabel`. The same definition works on a server.
/// The enum derives Clone, Copy, Debug, PartialEq and Eq. Add other derives above it.
///
/// ```
/// use soapbox::prelude::*;
/// items! {
///     enum Supply {
///         Rope,
///         Water { stack: 4, label: "Water flask", category: "Food" },
///     }
/// }
/// assert_eq!(Supply::Water.max_stack(), 4);
/// assert_eq!(Supply::Rope.item_spec().label, "Rope");
/// ```
#[macro_export]
macro_rules! items {
    ($(#[$attr:meta])* $vis:vis enum $name:ident {
        $($(#[$doc:meta])* $variant:ident $({ $($field:ident : $value:expr),* $(,)? })?),+ $(,)?
    }) => {
        $(#[$attr])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        $vis enum $name { $($(#[$doc])* $variant),+ }
        impl $name {
            /// Fixed details for this item.
            pub const fn item_spec(&self) -> $crate::inventory::ItemSpec {
                match self {
                    $(Self::$variant => $crate::inventory::ItemSpec {
                        $($($field: $value,)*)? ..$crate::inventory::ItemSpec::named(stringify!($variant))
                    }),+
                }
            }
        }
        impl $crate::inventory::Stackable for $name {
            fn max_stack(&self) -> u32 { self.item_spec().stack }
        }
        impl $crate::inventory::Weighable for $name {
            fn weight(&self) -> u64 { self.item_spec().weight }
        }
        impl $crate::inventory::Valuable for $name {
            fn value(&self) -> u64 { self.item_spec().value }
        }
        $crate::__soapbox_item_labels!($name);
    };
}

// Select the implementation in Soapbox. Calling games can name their client feature anything.
#[cfg(not(feature = "inventory-ui"))]
#[doc(hidden)]
#[macro_export]
macro_rules! __soapbox_item_labels {
    ($name:ident) => {};
}

#[cfg(feature = "inventory-ui")]
#[doc(hidden)]
#[macro_export]
macro_rules! __soapbox_item_labels {
    ($name:ident) => {
        impl $crate::inventory_ui::InventoryLabel for $name {
            fn label(&self) -> &str {
                self.item_spec().label
            }
            fn category(&self) -> &str {
                self.item_spec().category
            }
            fn tooltip(&self) -> &str {
                let spec = self.item_spec();
                if spec.tooltip.is_empty() { spec.label } else { spec.tooltip }
            }
            fn accent(&self) -> $crate::prelude::Color {
                let [r, g, b] = self.item_spec().accent;
                $crate::prelude::Color::srgb_u8(r, g, b)
            }
        }
    };
}
