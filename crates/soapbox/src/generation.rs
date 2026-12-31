//! Grow rooms inside a game-defined footprint. Store the layout with the match
//! so late arrivals can build the same walls without replaying random draws.
//!
//! ```
//! use soapbox::prelude::*;
//!
//! let mut rng = Rng::new(17);
//! let map = RoomLayout::grow(IVec2::ZERO, 6, 1, |p| p.abs().max_element() <= 1, &mut rng).unwrap();
//! assert_eq!(map.rooms().len(), 6);
//! assert!(map.neighbors(IVec2::ZERO).next().is_some());
//! ```
//!
//! A 3D building can use one layout per floor. Place rooms in the XZ plane
//! and doors midway between them. The game chooses where to connect floors.
//!
//! ```
//! use soapbox::prelude::*;
//!
//! let floor = RoomLayout::grow(IVec2::ZERO, 2, 0, |_| true, &mut Rng::new(3)).unwrap();
//! let at = |p: IVec2| Vec3::new(p.x as f32 * 8., 3., p.y as f32 * 8.);
//! let [a, b] = floor.doors()[0].map(at);
//! let doorway = a.midpoint(b);
//! assert_eq!(doorway.y, 3.);
//! assert_eq!(doorway.distance(a), 4.);
//! ```

mod grid;
pub use grid::RoomGrid;

use crate::rng::Rng;
use bevy::{
    math::IVec2,
    platform::collections::{HashMap, HashSet},
};
use serde::{Deserialize, Serialize};

/// Equal-sized rooms at integer coordinates, joined by two-way doors.
/// The game chooses room dimensions, contents and which doors start locked.
/// Deserialization requires a nonempty, connected set of unique rooms.
/// Each door must link two adjacent rooms exactly once.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "LayoutData")]
pub struct RoomLayout {
    rooms: Vec<IVec2>,
    doors: Vec<[IVec2; 2]>,
}

#[derive(Deserialize)]
#[serde(rename = "RoomLayout")]
struct LayoutData {
    rooms: Vec<IVec2>,
    doors: Vec<[IVec2; 2]>,
}

impl TryFrom<LayoutData> for RoomLayout {
    type Error = &'static str;

    fn try_from(data: LayoutData) -> Result<Self, Self::Error> {
        let LayoutData { rooms, doors } = data;
        let &start = rooms.first().ok_or("a layout needs an entrance")?;
        let mut exits = HashMap::<IVec2, Vec<IVec2>>::default();
        for &room in &rooms {
            if exits.insert(room, Vec::new()).is_some() {
                return Err("duplicate room");
            }
        }
        for &[a, b] in &doors {
            // Coordinate subtraction can overflow for invalid inputs at opposite grid edges.
            if !matches!((a.x.abs_diff(b.x), a.y.abs_diff(b.y)), (0, 1) | (1, 0)) {
                return Err("door must join adjacent rooms");
            }
            for (from, to) in [(a, b), (b, a)] {
                let neighbors = exits.get_mut(&from).ok_or("door references a missing room")?;
                if neighbors.contains(&to) {
                    return Err("duplicate door");
                }
                neighbors.push(to);
            }
        }
        let mut pending = vec![start];
        while let Some(room) = pending.pop() {
            if let Some(neighbors) = exits.remove(&room) {
                pending.extend(neighbors);
            }
        }
        if !exits.is_empty() {
            return Err("room unreachable from the entrance");
        }
        Ok(Self { rooms, doors })
    }
}

impl RoomLayout {
    /// Grow exactly `count` connected rooms from `start`, then add up to
    /// `extra_doors` shortcuts between adjacent rooms. Keep `allowed` stable
    /// throughout the call. Returns `None` for zero rooms, a forbidden start
    /// or too little connected space. Failed attempts can consume random draws.
    pub fn grow(
        start: IVec2,
        count: usize,
        extra_doors: usize,
        allowed: impl Fn(IVec2) -> bool,
        rng: &mut Rng,
    ) -> Option<Self> {
        if count == 0 || !allowed(start) {
            return None;
        }
        let mut map = Self { rooms: vec![start], doors: Vec::new() };
        let mut occupied = HashSet::<IVec2>::default();
        let mut frontier = Vec::new();
        let mut shortcuts = Vec::new();
        let mut room = start;
        loop {
            occupied.insert(room);
            // Each edge enters the frontier once, from its first occupied end.
            // Never draw from hash iteration order.
            for step in [IVec2::X, IVec2::Y, IVec2::NEG_X, IVec2::NEG_Y] {
                if let Some(next) = room.checked_add(step)
                    && !occupied.contains(&next)
                    && allowed(next)
                {
                    frontier.push([room, next]);
                }
            }
            if map.rooms.len() == count {
                break;
            }
            loop {
                if frontier.is_empty() {
                    return None;
                }
                let edge = frontier.swap_remove(rng.below(frontier.len()));
                if occupied.contains(&edge[1]) {
                    shortcuts.push(edge);
                } else {
                    room = edge[1];
                    map.rooms.push(room);
                    map.doors.push(edge);
                    break;
                }
            }
        }
        if extra_doors > 0 {
            shortcuts.extend(frontier.into_iter().filter(|edge| occupied.contains(&edge[1])));
            rng.shuffle(&mut shortcuts);
            map.doors.extend(shortcuts.into_iter().take(extra_doors));
        }
        Some(map)
    }

    /// Rooms in generation order, starting with the entrance.
    pub fn rooms(&self) -> &[IVec2] {
        &self.rooms
    }

    /// Each doorway once, with a room on either side.
    pub fn doors(&self) -> &[[IVec2; 2]] {
        &self.doors
    }

    /// Rooms one door away, including any the game has locked.
    pub fn neighbors(&self, room: IVec2) -> impl Iterator<Item = IVec2> + '_ {
        self.doors.iter().filter_map(move |&[a, b]| {
            if a == room {
                Some(b)
            } else if b == room {
                Some(a)
            } else {
                None
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_connected_space_counts_and_grid_edges_do_not_wrap() {
        let mut rng = Rng::new(1);
        let start = IVec2::new(i32::MAX, 0);
        let allowed = |p: IVec2| p.y == 0 && p.x != i32::MAX - 2;
        assert!(RoomLayout::grow(start, 0, 0, allowed, &mut rng).is_none());
        assert!(RoomLayout::grow(start, 1, 0, |_| false, &mut rng).is_none());
        assert!(RoomLayout::grow(start, 3, 0, allowed, &mut rng).is_none());
        let map = RoomLayout::grow(start, 2, 1, allowed, &mut rng).unwrap();
        assert_eq!(map.rooms(), [start, start - IVec2::X]);
        assert_eq!(map.doors(), [[start, start - IVec2::X]]);
    }

    #[test]
    fn declining_shortcuts_skips_their_random_draws() {
        let after = |extra| {
            let mut rng = Rng::new(4);
            RoomLayout::grow(IVec2::ZERO, 9, extra, |p| p.abs().max_element() <= 1, &mut rng).unwrap();
            rng.next_u64()
        };
        assert_ne!(after(0), after(1));
    }

    #[test]
    fn shortcuts_preserve_the_seeded_tree_and_do_not_duplicate_doors() {
        for seed in 0..128 {
            let build = |extra| {
                RoomLayout::grow(IVec2::ZERO, 9, extra, |p| p.abs().max_element() <= 1, &mut Rng::new(seed)).unwrap()
            };
            let tree = build(0);
            let full = build(9);
            assert_eq!(tree.rooms(), full.rooms());
            assert_eq!(tree.doors().len(), 8);
            assert!(full.doors().starts_with(tree.doors()));
            assert_eq!(build(2).doors().len(), 10);
            assert_eq!(full.doors().len(), 12);
            for (i, &room) in tree.rooms().iter().enumerate().skip(1) {
                assert!(tree.neighbors(room).any(|n| tree.rooms()[..i].contains(&n)));
            }
            for &room in full.rooms() {
                let neighbors: Vec<_> = full.neighbors(room).collect();
                for &other in full.rooms() {
                    assert_eq!(neighbors.contains(&other), (room - other).abs().element_sum() == 1);
                }
            }
        }
    }

    #[test]
    fn shortcuts_stop_at_the_boundary_of_the_rooms_actually_placed() {
        let footprint = |p: IVec2| p.abs().max_element() <= 1;
        for count in [1, 5, 8] {
            for seed in 0..32 {
                let map = RoomLayout::grow(IVec2::ZERO, count, usize::MAX, footprint, &mut Rng::new(seed)).unwrap();
                assert_eq!(map.rooms().len(), count);
                let mut expected = Vec::new();
                for &room in map.rooms() {
                    for step in [IVec2::X, IVec2::Y] {
                        if map.rooms().contains(&(room + step)) {
                            expected.push([room, room + step]);
                        }
                    }
                }
                assert_eq!(map.doors().len(), expected.len());
                for [a, b] in expected {
                    assert!(map.doors().contains(&[a, b]) || map.doors().contains(&[b, a]));
                }
            }
        }
    }

    #[test]
    fn decoding_keeps_room_and_door_order_and_rejects_malformed_layouts() {
        let map = RoomLayout::grow(IVec2::ZERO, 12, 3, |_| true, &mut Rng::new(4)).unwrap();
        let encoded = serde_json::to_vec(&map).unwrap();
        assert_eq!(serde_json::from_slice::<RoomLayout>(&encoded).unwrap(), map);
        let a = IVec2::ZERO;
        let b = IVec2::X;
        let c = IVec2::Y;
        let min = IVec2::new(i32::MIN, 0);
        let max = IVec2::new(i32::MAX, 0);
        for (rooms, doors) in [
            (vec![], vec![]),
            (vec![a, a], vec![]),
            (vec![a, b], vec![[a, c]]),
            (vec![a, b], vec![[c, a]]),
            (vec![a], vec![[a, a]]),
            (vec![b, c], vec![[b, c]]),
            (vec![a, 2 * b], vec![[a, 2 * b]]),
            (vec![max, min], vec![[max, min]]),
            (vec![a, b], vec![[a, b], [b, a]]),
            (vec![a, b, c], vec![[a, b]]),
        ] {
            let bad = RoomLayout { rooms, doors };
            let encoded = serde_json::to_vec(&bad).unwrap();
            assert!(serde_json::from_slice::<RoomLayout>(&encoded).is_err(), "accepted {bad:?}");
        }
    }
}
