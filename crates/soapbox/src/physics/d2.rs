//! Physics in two dimensions.

pub use avian2d as avian;
#[cfg(feature = "multiplayer")]
use lightyear::avian2d as lightyear_avian;
type Vector = bevy::prelude::Vec2;
type Direction = bevy::prelude::Dir2;

#[path = "shared.rs"]
mod shared;
pub use shared::*;

/// Show something at a place, with its front the way it goes.
fn face(transform: &mut bevy::prelude::Transform, at: Vector, velocity: Vector) {
    transform.translation = at.extend(transform.translation.z);
    if velocity != Vector::ZERO {
        transform.rotation = bevy::prelude::Quat::from_rotation_z(velocity.to_angle());
    }
}

/// Which way it is from one place to another, and how far.
fn point_along(from: Vector, to: Vector) -> Option<(Direction, f32)> {
    Direction::new_and_length(to - from).ok()
}
