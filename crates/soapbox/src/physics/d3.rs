//! Physics in three dimensions.

pub use avian3d as avian;
#[cfg(feature = "multiplayer")]
use lightyear::avian3d as lightyear_avian;
type Vector = bevy::prelude::Vec3;
type Direction = bevy::prelude::Dir3;

#[path = "shared.rs"]
mod shared;
pub use shared::*;
