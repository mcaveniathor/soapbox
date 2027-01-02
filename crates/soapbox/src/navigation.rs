//! Find shortest routes on a finite map where each step costs the same.
//! Supply the exits that are usable right now. Rebuild after a door changes.
//!
//! ```
//! use soapbox::prelude::*;
//!
//! let exits = [vec![1, 2], vec![0], vec![3], vec![]];
//! let routes = routes_from(0, |i: usize| exits[i].iter().copied());
//! assert_eq!(routes.path_to(3), Some(vec![0, 2, 3]));
//! assert_eq!(routes.next_step_to(3), Some(2));
//! let supplies = [("fuel", 3), ("wood", 2), ("food", 1)];
//! assert_eq!(routes.nearest_by_key(supplies, |&(kind, room)| (room, kind)), Some(("food", 1)));
//! ```

use bevy::platform::collections::HashMap;
use std::hash::Hash;

/// The reachable part of a map, with one shortest route to each destination.
#[derive(Debug, Clone)]
pub struct Routes<N> {
    order: Vec<Step<N>>,
    indices: HashMap<N, usize>,
}

#[derive(Debug, Clone)]
struct Step<N> {
    node: N,
    distance: usize,
    // Indices in discovery order. The start points to itself.
    parent: usize,
    first: usize,
}

/// Search breadth first from `start`, which is always reachable.
/// Supply a finite graph of exits. One-way links are allowed. When routes
/// tie, earlier exits win, so use a stable order to reproduce a path.
pub fn routes_from<N: Copy + Eq + Hash, I: IntoIterator<Item = N>>(
    start: N,
    mut exits: impl FnMut(N) -> I,
) -> Routes<N> {
    let mut indices = HashMap::default();
    indices.insert(start, 0);
    // Keep the work queue as the stable discovery order for callers.
    let mut order = vec![Step { node: start, distance: 0, parent: 0, first: 0 }];
    let mut cursor = 0;
    while let Some(&Step { node, distance, first, .. }) = order.get(cursor) {
        for next in exits(node) {
            indices.entry(next).or_insert_with(|| {
                let index = order.len();
                // Every descendant takes the same first exit from the start.
                let first = if cursor == 0 { index } else { first };
                order.push(Step { node: next, distance: distance + 1, parent: cursor, first });
                index
            });
        }
        cursor += 1;
    }
    Routes { order, indices }
}

impl<N: Copy + Eq + Hash> Routes<N> {
    /// Reachable nodes and their minimum step counts, starting with the origin
    /// at zero. Equal distances follow discovery order. Each node appears once.
    pub fn reachable(&self) -> impl ExactSizeIterator<Item = (N, usize)> + DoubleEndedIterator + '_ {
        self.order.iter().map(|step| (step.node, step.distance))
    }

    /// Fewest steps from the start, or `None` if the destination is unreachable.
    pub fn distance_to(&self, destination: N) -> Option<usize> {
        self.indices.get(&destination).map(|&i| self.order[i].distance)
    }

    /// Choose the target reachable in the fewest steps. For each candidate
    /// supply its node and a tie breaker, such as a player's slot. Lower
    /// keys win, then earlier candidates. Targets at the start count as
    /// zero steps. Returns `None` if no candidate is reachable.
    pub fn nearest_by_key<T, K: Ord>(
        &self,
        targets: impl IntoIterator<Item = T>,
        mut locate: impl FnMut(&T) -> (N, K),
    ) -> Option<T> {
        targets
            .into_iter()
            .filter_map(|target| {
                let (node, key) = locate(&target);
                Some(((self.distance_to(node)?, key), target))
            })
            .min_by(|(a, _), (b, _)| a.cmp(b))
            .map(|(_, target)| target)
    }

    /// First node after the start on the same route as [`Self::path_to`],
    /// with one map lookup and no allocation. Returns `None` at the destination or
    /// when it is unreachable.
    pub fn next_step_to(&self, destination: N) -> Option<N> {
        let step = &self.order[*self.indices.get(&destination)?];
        match step.distance {
            0 => None,
            1 => Some(destination),
            _ => Some(self.order[step.first].node),
        }
    }

    /// A shortest path including both endpoints, or `None` if unreachable.
    pub fn path_to(&self, destination: N) -> Option<Vec<N>> {
        let mut index = *self.indices.get(&destination)?;
        let mut path = Vec::with_capacity(self.order[index].distance + 1);
        path.push(destination);
        while index != 0 {
            index = self.order[index].parent;
            path.push(self.order[index].node);
        }
        path.reverse();
        Some(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nearest_targets_keep_their_payload_and_use_keys_only_on_ties() {
        let routes = routes_from(0, |i| (i < 2).then_some(i + 1));
        let targets = [(3, 0, "blocked"), (2, 1, "far"), (1, 3, "east"), (1, 2, "west")];
        let locate = |&(room, key, _): &(i32, u8, &str)| (room, key);
        assert_eq!(routes.nearest_by_key(targets, locate), Some(targets[3]));
        assert_eq!(routes.nearest_by_key(targets.into_iter().rev(), locate), Some(targets[3]));
        assert_eq!(routes.nearest_by_key([targets[0]], locate), None);
        let here = (0, 9, "here");
        assert_eq!(routes.nearest_by_key([targets[2], here, (0, 9, "later")], locate), Some(here));
    }

    #[test]
    fn each_reachable_node_is_expanded_once() {
        let mut expanded = Vec::new();
        let routes = routes_from(0, |at| {
            assert!(!expanded.contains(&at), "expanded {at} twice");
            expanded.push(at);
            [at, (at + 1) % 3]
        });
        assert_eq!(expanded, [0, 1, 2]);
        assert_eq!(routes.reachable().next_back(), Some((2, 2)));
    }

    #[test]
    fn first_steps_follow_the_winning_branch_after_routes_merge() {
        let exits: &[&[usize]] = &[&[2, 1], &[3, 4], &[3], &[5], &[6], &[7], &[8], &[], &[]];
        let routes = routes_from(0, |i: usize| exits[i].iter().copied());
        assert_eq!(routes.path_to(7), Some(vec![0, 2, 3, 5, 7]));
        assert_eq!(routes.path_to(8), Some(vec![0, 1, 4, 6, 8]));
        for (node, distance) in routes.reachable() {
            let path = routes.path_to(node).unwrap();
            assert_eq!(path.len(), distance + 1);
            assert_eq!(routes.next_step_to(node), path.get(1).copied());
        }
    }

    #[test]
    fn a_stairway_can_link_two_floors() {
        use bevy::math::IVec3;
        let [start, foot, landing, end] = [IVec3::ZERO, IVec3::X, IVec3::X + IVec3::Y, IVec3::ONE];
        let links = [(start, foot), (foot, landing), (landing, end)];
        let search = |open| {
            routes_from(start, |room| {
                links.iter().filter_map(move |&(a, b)| (a == room && (a.y == b.y || open)).then_some(b))
            })
        };
        assert_eq!(search(false).distance_to(end), None);
        assert_eq!(search(true).path_to(end), Some(vec![start, foot, landing, end]));
        assert_eq!(search(true).next_step_to(end), Some(foot));
    }

    #[test]
    fn cycles_and_one_way_exits_preserve_shortest_paths_and_tie_order() {
        let map = [vec![0, 2, 1, 2], vec![3, 4], vec![3], vec![4], vec![]];
        let search = |start: usize| routes_from(start, |i| map[i].iter().copied());
        let routes = search(0);
        assert_eq!(routes.reachable().collect::<Vec<_>>(), [(0, 0), (2, 1), (1, 1), (3, 2), (4, 2)]);
        assert_eq!(search(4).reachable().collect::<Vec<_>>(), [(4, 0)]);
        assert_eq!(routes.path_to(0), Some(vec![0]));
        assert_eq!(routes.path_to(3), Some(vec![0, 2, 3]));
        assert_eq!(routes.path_to(4), Some(vec![0, 1, 4]));
        assert_eq!(routes.next_step_to(0), None);
        assert_eq!(routes.next_step_to(1), Some(1));
        assert_eq!(routes.next_step_to(3), Some(2));
        assert_eq!(routes.next_step_to(4), Some(1));
        assert_eq!(search(4).next_step_to(0), None);
        assert_eq!(routes.distance_to(4), Some(2));
        assert_eq!(search(4).path_to(0), None);
        assert_eq!(search(4).distance_to(0), None);
    }
}
