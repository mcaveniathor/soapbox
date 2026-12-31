use std::collections::{BTreeMap, BTreeSet};

/// A region in game coordinates. The game chooses its shape and whether
/// the boundary counts as inside.
pub trait TriggerZone {
    /// A position, usually `Vec2` or `Vec3`.
    type Position;
    /// Whether the position is inside the region.
    fn contains(&self, position: Self::Position) -> bool;
}

/// One actor's transition on a fixed tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ZoneEvent<K> {
    /// Outside or absent last tick, now inside.
    Entered(K),
    /// Inside on both ticks.
    Stayed(K),
    /// Previously inside, now outside or absent.
    Exited(K),
}

/// Track one zone using stable actor keys. Keep this with the simulation
/// state and reset it when the zone is replaced or a round restarts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ZoneOccupants<K>(BTreeMap<K, u32>);

impl<K> Default for ZoneOccupants<K> {
    fn default() -> Self {
        Self(BTreeMap::new())
    }
}

impl<K: Ord + Copy> ZoneOccupants<K> {
    /// Consecutive ticks inside, starting at one. Zero means outside.
    pub fn ticks_inside(&self, key: K) -> u32 {
        self.0.get(&key).copied().unwrap_or(0)
    }

    /// Sample the whole zone once per fixed tick. Return one event per
    /// current or previous occupant, in key order. Any point inside counts
    /// for an actor with several points. Missing actors leave the zone.
    pub fn update<Z: TriggerZone>(
        &mut self,
        zone: &Z,
        actors: impl IntoIterator<Item = (K, Z::Position)>,
    ) -> Vec<ZoneEvent<K>> {
        let inside: BTreeSet<_> = actors.into_iter().filter_map(|(key, at)| zone.contains(at).then_some(key)).collect();
        let mut events = Vec::new();
        self.0.retain(|&key, ticks| {
            if inside.contains(&key) {
                *ticks = ticks.saturating_add(1);
                events.push(ZoneEvent::Stayed(key));
                true
            } else {
                events.push(ZoneEvent::Exited(key));
                false
            }
        });
        for key in inside {
            if let std::collections::btree_map::Entry::Vacant(entry) = self.0.entry(key) {
                entry.insert(1);
                events.push(ZoneEvent::Entered(key));
            }
        }
        events.sort_unstable_by_key(|e| match e {
            ZoneEvent::Entered(key) | ZoneEvent::Stayed(key) | ZoneEvent::Exited(key) => *key,
        });
        events
    }
}

#[cfg(test)]
mod tests {
    use super::{ZoneEvent::*, *};
    use bevy::math::Vec3;

    struct Sphere;
    impl TriggerZone for Sphere {
        type Position = Vec3;
        fn contains(&self, p: Vec3) -> bool {
            p.length_squared() <= 1.
        }
    }

    #[test]
    fn one_event_per_actor_in_key_order_even_when_an_actor_disappears() {
        let mut zone = ZoneOccupants::default();
        let outside = Vec3::Z * 2.;
        assert_eq!(
            zone.update(&Sphere, [(4, Vec3::X), (2, Vec3::Z), (4, outside), (3, outside)]),
            [Entered(2), Entered(4)]
        );
        assert_eq!(zone.ticks_inside(4), 1);
        assert_eq!(
            zone.update(&Sphere, [(4, Vec3::X), (4, Vec3::Y), (1, Vec3::ZERO)]),
            [Entered(1), Exited(2), Stayed(4)]
        );
        assert_eq!(zone.ticks_inside(4), 2);
        assert_eq!(zone.ticks_inside(2), 0);
        assert_eq!(zone.update(&Sphere, [(4, outside)]), [Exited(1), Exited(4)]);
        assert!(zone.update(&Sphere, []).is_empty());
        assert_eq!(zone.update(&Sphere, [(4, Vec3::Z)]), [Entered(4)]);
        assert_eq!(zone.ticks_inside(4), 1);
    }
}
