use super::RoomLayout;
use bevy::{
    math::{IVec2, Vec2},
    platform::collections::HashSet,
    shape::Aabb2d,
};

/// World dimensions for a [`RoomLayout`]. Cell (0, 0) is centered at the origin.
/// Use local coordinates where the wall thickness and door width are large
/// enough to distinguish at `f32` precision.
///
/// Both placement and wall generation ask about doors in the order of
/// endpoints stored in [`RoomLayout::doors`]. Use the same rule for both,
/// or give characters and sight different access through a door.
///
/// ```
/// use soapbox::prelude::*;
///
/// let map = RoomLayout::grow(IVec2::ZERO, 2, 0, |_| true, &mut Rng::new(7)).unwrap();
/// let grid = RoomGrid::new(Vec2::new(10., 8.), 1., 3.).unwrap();
/// let [a, b] = map.doors()[0].map(|room| grid.center(room));
/// let threshold = a.midpoint(b);
/// assert!(grid.can_stand(&map, threshold, 1., |_| true));
/// assert!(!grid.can_stand(&map, threshold, 1., |_| false));
/// let walls = grid.wall_sections(&map, |_| true);
/// assert_eq!(walls.len(), 8); // Six outside walls and two sides of the doorway.
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RoomGrid {
    size: Vec2,
    wall: f32,
    width: f32,
}

impl RoomGrid {
    /// Set the distance between room centers on each axis, the thickness
    /// of a shared wall and the clear width of a centered doorway. All must
    /// be positive and finite. The opening must fit inside both room spans.
    pub const fn new(size: Vec2, wall: f32, width: f32) -> Option<Self> {
        if size.x.is_finite()
            && size.y.is_finite()
            && wall > 0.
            && width > 0.
            && width <= size.x - wall
            && width <= size.y - wall
        {
            Some(Self { size, wall, width })
        } else {
            None
        }
    }

    /// Center of a cell, whether or not it contains a room.
    pub fn center(self, room: IVec2) -> Vec2 {
        room.as_vec2() * self.size
    }

    /// Cell containing a world position. Ties round away from the origin.
    /// Use finite positions within the grid's integer coordinate range.
    pub fn cell_at(self, at: Vec2) -> IVec2 {
        (at / self.size).round().as_ivec2()
    }

    /// Can an axis-aligned square with this half-size stand here? Touching
    /// a wall is allowed. A half-size of zero tests a point. Use small steps
    /// for movement since this checks only the destination.
    pub fn can_stand(self, layout: &RoomLayout, at: Vec2, half_size: f32, open: impl Fn([IVec2; 2]) -> bool) -> bool {
        if !at.is_finite() || !half_size.is_finite() || half_size < 0. {
            return false;
        }
        let room = self.cell_at(at);
        let offset = at - self.center(room);
        let limit = (self.size - self.wall) * 0.5 - half_size;
        if offset.abs().cmple(limit).all() {
            return layout.rooms().contains(&room);
        }
        let clearance = self.width * 0.5 - half_size;
        layout.doors().iter().any(|&door @ [a, b]| {
            let next = if room == a {
                b
            } else if room == b {
                a
            } else {
                return false;
            };
            let toward = (next - room).as_vec2();
            offset.dot(toward) > 0. && offset.perp_dot(toward).abs() <= clearance && open(door)
        })
    }

    /// Build one snapshot of the solid walls, in room order. Shared edges
    /// appear once. Open doors leave a gap between two sections. Sections
    /// overlap at corners. Rebuild when the set of open doors changes.
    pub fn wall_sections(self, layout: &RoomLayout, open: impl Fn([IVec2; 2]) -> bool) -> Vec<Aabb2d> {
        let rooms: HashSet<_> = layout.rooms().iter().copied().collect();
        let mut openings = HashSet::<[IVec2; 2]>::default();
        for &door @ [a, b] in layout.doors() {
            if open(door) {
                openings.insert(door);
                openings.insert([b, a]);
            }
        }
        let mut walls = Vec::new();
        for &room in layout.rooms() {
            for step in [IVec2::X, IVec2::Y, IVec2::NEG_X, IVec2::NEG_Y] {
                let other = room.checked_add(step);
                if step.element_sum() < 0 && other.is_some_and(|r| rooms.contains(&r)) {
                    continue;
                }
                let mid = self.center(room) + step.as_vec2() * self.size * 0.5;
                let normal = step.as_vec2().abs();
                let along = normal.perp().abs();
                let span = self.size.dot(along) + self.wall;
                if other.is_some_and(|r| openings.contains(&[room, r])) {
                    let half = (span - self.width) * 0.25;
                    let extents = normal * (self.wall * 0.5) + along * half;
                    let offset = along * (half + self.width * 0.5);
                    for at in [mid - offset, mid + offset] {
                        walls.push(Aabb2d::new(at, extents));
                    }
                } else {
                    walls.push(Aabb2d::new(mid, (normal * self.wall + along * span) * 0.5));
                }
            }
        }
        walls
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rng::Rng;

    const GRID: RoomGrid = RoomGrid::new(Vec2::new(12., 8.), 2., 4.).unwrap();

    #[test]
    fn doorways_must_fit_on_both_axes() {
        for size in [Vec2::new(8., 12.), Vec2::new(12., 8.)] {
            assert!(RoomGrid::new(size, 2., 6.).is_some());
            assert!(RoomGrid::new(size, 2., 6.01).is_none());
            for bad in [0., -1., f32::NAN, f32::INFINITY] {
                assert!(RoomGrid::new(size, bad, 3.).is_none());
                assert!(RoomGrid::new(size, 1., bad).is_none());
                assert!(RoomGrid::new(Vec2::new(bad, 8.), 1., 3.).is_none());
                assert!(RoomGrid::new(Vec2::new(8., bad), 1., 3.).is_none());
            }
        }
    }

    #[test]
    fn a_character_can_touch_both_jambs_but_cannot_overlap_either() {
        let rooms = [IVec2::ZERO, IVec2::NEG_X];
        let map = RoomLayout::grow(rooms[0], 2, 0, |p| rooms.contains(&p), &mut Rng::new(4)).unwrap();
        let fits = |x, y, half| GRID.can_stand(&map, Vec2::new(x, y), half, |door| door == rooms);
        assert_eq!(GRID.cell_at(Vec2::new(-6., 4.)), IVec2::new(-1, 1));
        for x in [-7., -6., -5.] {
            assert!(fits(x, 0., 2.));
            assert!(!fits(x, 0., 2.01));
            for sign in [-1., 1.] {
                assert!(fits(x, sign, 1.));
                assert!(!fits(x, sign * 1.01, 1.));
            }
            assert!(!GRID.can_stand(&map, Vec2::new(x, 0.), 1., |_| false));
        }
        assert!(fits(5., 0., 0.));
        assert!(!fits(5.01, 0., 0.));
        assert!(!fits(12., 0., 0.));
        for bad in [-1., f32::NAN, f32::INFINITY] {
            assert!(!fits(0., 0., bad));
        }
        assert!(!fits(f32::NAN, 0., 0.));
    }

    #[test]
    fn placement_agrees_with_solid_sections_across_a_floor() {
        for seed in 0..8 {
            let map = RoomLayout::grow(IVec2::ZERO, 8, 1, |p| p.abs().max_element() <= 1, &mut Rng::new(seed)).unwrap();
            let open = |door| door != map.doors()[0];
            let walls = GRID.wall_sections(&map, open);
            for &room in map.rooms() {
                for x in -12..=12 {
                    for y in -8..=8 {
                        let at = GRID.center(room) + Vec2::new(x as f32, y as f32) * 0.5;
                        for half in [0.5, 1., 2., 2.5] {
                            let overlaps = walls
                                .iter()
                                .any(|wall| (at + half).cmpgt(wall.min).all() && (at - half).cmplt(wall.max).all());
                            assert_eq!(GRID.can_stand(&map, at, half, open), !overlaps, "{seed} {at} {half}");
                        }
                    }
                }
            }
        }
    }
}
