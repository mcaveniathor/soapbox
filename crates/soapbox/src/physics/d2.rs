//! Physics in two dimensions.

pub use avian2d as avian;
#[cfg(feature = "multiplayer")]
use lightyear::avian2d as lightyear_avian;
type Vector = bevy::prelude::Vec2;
type Direction = bevy::prelude::Dir2;

#[path = "shared.rs"]
mod shared;
pub use shared::*;
