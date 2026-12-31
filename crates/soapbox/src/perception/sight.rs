use bevy::{
    math::{Dir2, Dir3, NormedVectorSpace, Vec2, Vec3},
    shape::{Aabb2d, Aabb3d, RayCast2d, RayCast3d},
};

/// Use the same cover for targeting and drawing a field of view. Slices of
/// Bevy boxes work for small maps. Implement [`Self::sight_distance`] on a
/// game's spatial index to use the same checks on larger maps.
///
/// ```
/// use bevy::shape::Aabb2d;
/// use soapbox::prelude::*;
///
/// let cover = [Aabb2d::new(Vec2::X * 3., Vec2::ONE)];
/// let cone = VisionCone { range: 8., half_angle: 0.5 };
/// assert_eq!(cover.sight_distance(Vec2::ZERO, Dir2::X, cone.range), 2.);
/// assert!(!cone.sees(Vec2::ZERO, Vec2::X, Vec2::X * 4., |a, b| cover.clear_between(a, b)));
/// ```
pub trait LineOfSight {
    /// World coordinates, usually `Vec2` or `Vec3`.
    type Position: NormedVectorSpace<Scalar = f32>;
    /// Unit direction constructed by normalizing a displacement.
    type Direction: TryFrom<Self::Position>;

    /// Distance to the first obstruction, or `range` if nothing blocks the ray.
    /// Return zero for nonfinite origins or ranges and for nonpositive ranges.
    fn sight_distance(&self, from: Self::Position, direction: Self::Direction, range: f32) -> f32;

    /// Whether the target is visible from the origin. An obstruction exactly
    /// at the target allows sight. A zero-length segment is clear. Nonfinite
    /// distances block sight.
    fn clear_between(&self, from: Self::Position, to: Self::Position) -> bool {
        let delta = to - from;
        let length = delta.norm();
        if length == 0. {
            return true;
        }
        length.is_finite()
            && Self::Direction::try_from(delta).is_ok_and(|dir| self.sight_distance(from, dir, length) >= length)
    }
}

impl LineOfSight for [Aabb2d] {
    type Position = Vec2;
    type Direction = Dir2;

    fn sight_distance(&self, from: Vec2, direction: Dir2, range: f32) -> f32 {
        if !from.is_finite() || !range.is_finite() || range <= 0. {
            return 0.;
        }
        let ray = RayCast2d::new(from, direction, range);
        self.iter().filter_map(|wall| ray.aabb_intersection_at(wall)).fold(range, f32::min)
    }
}

impl LineOfSight for [Aabb3d] {
    type Position = Vec3;
    type Direction = Dir3;

    fn sight_distance(&self, from: Vec3, direction: Dir3, range: f32) -> f32 {
        if !from.is_finite() || !range.is_finite() || range <= 0. {
            return 0.;
        }
        let ray = RayCast3d::new(from, direction, range);
        self.iter().filter_map(|wall| ray.aabb_intersection_at(wall)).fold(range, f32::min)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_wall_clips_the_ray_but_its_near_face_is_visible() {
        let wall = |x| Aabb2d::new(Vec2::X * x, Vec2::ONE);
        let mut walls = [wall(8.), wall(4.)];
        let eye = Vec2::X;
        for _ in 0..2 {
            assert_eq!(walls.sight_distance(eye, Dir2::X, 10.), 2.);
            assert_eq!(walls.sight_distance(eye, Dir2::X, 1.), 1.);
            assert_eq!(walls.sight_distance(eye, Dir2::NEG_X, 10.), 10.);
            assert!(walls.clear_between(eye, Vec2::X * 3.));
            assert!(!walls.clear_between(eye, Vec2::X * 3.01));
            assert!(!walls.clear_between(Vec2::X * 6., eye));
            assert!(walls.clear_between(eye, eye));
            assert!(!walls.clear_between(Vec2::X * 4., eye));
            walls.reverse();
        }
    }

    #[test]
    fn elevated_sight_clears_low_cover() {
        let walls = [Aabb3d::new(Vec3::Z * 5., Vec3::ONE)];
        assert_eq!(walls.sight_distance(Vec3::ZERO, Dir3::Z, 9.), 4.);
        assert!(!walls.clear_between(Vec3::ZERO, Vec3::Z * 9.));
        assert!(walls.clear_between(Vec3::Y * 2., Vec3::new(0., 2., 9.)));
        assert!(!walls.clear_between(Vec3::Y * 2., Vec3::new(0., -2., 9.)));
    }

    #[test]
    fn invalid_rays_never_see_past_cover() {
        let flat: &[Aabb2d] = &[];
        let space: &[Aabb3d] = &[];
        for bad in [-1., 0., f32::NAN, f32::INFINITY] {
            assert_eq!(flat.sight_distance(Vec2::ZERO, Dir2::X, bad), 0.);
            assert_eq!(space.sight_distance(Vec3::ZERO, Dir3::X, bad), 0.);
        }
        assert_eq!(flat.sight_distance(Vec2::NAN, Dir2::X, 1.), 0.);
        assert_eq!(space.sight_distance(Vec3::INFINITY, Dir3::X, 1.), 0.);
        assert!(!flat.clear_between(Vec2::NAN, Vec2::X));
        assert!(!space.clear_between(Vec3::INFINITY, Vec3::INFINITY));
        assert!(!space.clear_between(Vec3::ZERO, Vec3::splat(f32::MAX)));
    }
}
