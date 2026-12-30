//! Physics in three dimensions.

pub use avian3d as avian;
#[cfg(feature = "multiplayer")]
use lightyear::avian3d as lightyear_avian;
type Vector = bevy::prelude::Vec3;
type Direction = bevy::prelude::Dir3;

#[path = "shared.rs"]
mod shared;
pub use shared::*;

/// Show something at a place, with its front the way it goes.
fn face(transform: &mut bevy::prelude::Transform, at: Vector, velocity: Vector) {
    transform.translation = at;
    if let Ok(towards) = Direction::new(velocity) {
        transform.look_to(towards, Vector::Y);
    }
}

/// Which way it is from one place to another, and how far.
fn point_along(from: Vector, to: Vector) -> Option<(Direction, f32)> {
    Direction::new_and_length(to - from).ok()
}

#[cfg(test)]
mod tests {
    use bevy::prelude::Transform;

    use super::*;

    #[test]
    fn the_front_goes_first_also_straight_down() {
        for way in [Vector::X, Vector::NEG_Y, Vector::new(1.0, -2.0, 3.0)] {
            let mut shown = Transform::default();
            face(&mut shown, Vector::ONE, way * 7.0);
            assert_eq!(shown.translation, Vector::ONE);
            assert!(shown.forward().dot(way.normalize()) > 0.999, "{way} is shown as {:?}", shown.forward());
        }
    }
}
