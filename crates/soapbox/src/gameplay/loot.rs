use crate::rng::Rng;
use std::ops::RangeInclusive;

/// One possible reward. Quantities are inclusive. A reversed range
/// disables an entry and a rolled quantity of zero yields no reward.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LootEntry<T> {
    /// The game's item or supply ID.
    pub item: T,
    /// Minimum through maximum units.
    pub quantity: RangeInclusive<u32>,
    /// None for guaranteed rewards, otherwise a relative weight. Zero never wins.
    pub weight: Option<u32>,
}

impl<T> LootEntry<T> {
    /// Award once, before the random draws.
    pub const fn guaranteed(item: T, quantity: RangeInclusive<u32>) -> Self {
        Self { item, quantity, weight: None }
    }
    /// Include in the pool for random draws.
    pub const fn weighted(item: T, weight: u32, quantity: RangeInclusive<u32>) -> Self {
        Self { item, quantity, weight: Some(weight) }
    }
}

/// Rewards in stable order. Roll on the host and replicate the result,
/// or use the same seed and draw order on every copy.
pub trait LootTable {
    /// What the game grants for each reward.
    type Item;
    /// Guaranteed and weighted entries in table order.
    fn entries(&self) -> &[LootEntry<Self::Item>];
    /// Number of weighted draws, in addition to guaranteed entries.
    fn rolls(&self) -> u32 {
        1
    }
    /// Whether a weighted entry can win again in this roll of the table.
    fn with_replacement(&self) -> bool {
        true
    }
}

// Rng produces nonzero u64 values. Reject the incomplete last bucket so
// all outcomes have equal probability even on 32-bit targets.
fn below(rng: &mut Rng, bound: u64) -> u64 {
    let end = u64::MAX - u64::MAX % bound;
    loop {
        let draw = rng.next_u64();
        if draw <= end {
            return (draw - 1) % bound;
        }
    }
}

/// Roll guaranteed entries then weighted entries, stopping if the pool is
/// empty. Each result borrows its item ID. Repeated IDs stay separate.
/// Without replacement, each selected entry leaves the pool even if it
/// rolled zero units. The sum of weights must fit in a `u64`.
pub fn roll_loot<'a, L: LootTable>(table: &'a L, rng: &mut Rng) -> Vec<(&'a L::Item, u32)> {
    let mut rewards = Vec::new();
    let mut pool = Vec::new();
    let mut total = 0_u64;
    let mut grant = |entry: &'a LootEntry<L::Item>, rng: &mut Rng| {
        let (&lo, &hi) = (entry.quantity.start(), entry.quantity.end());
        let n = if lo == hi { lo } else { lo + below(rng, u64::from(hi - lo) + 1) as u32 };
        if n > 0 {
            rewards.push((&entry.item, n));
        }
    };
    for entry in table.entries().iter().filter(|e| !e.quantity.is_empty()) {
        match entry.weight {
            None => grant(entry, rng),
            Some(0) => (),
            Some(weight) => {
                let weight = u64::from(weight);
                total = total.checked_add(weight).expect("loot weights overflowed u64");
                pool.push((entry, weight));
            }
        }
    }
    for _ in 0..table.rolls() {
        if total == 0 {
            break;
        }
        let mut draw = below(rng, total);
        let index = pool
            .iter()
            .position(|&(_, weight)| {
                if draw < weight {
                    true
                } else {
                    draw -= weight;
                    false
                }
            })
            .unwrap();
        let (entry, weight) = pool[index];
        grant(entry, rng);
        if !table.with_replacement() {
            total -= weight;
            pool.remove(index);
        }
    }
    rewards
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Chest {
        items: Vec<LootEntry<char>>,
        replace: bool,
    }
    impl LootTable for Chest {
        type Item = char;
        fn entries(&self) -> &[LootEntry<char>] {
            &self.items
        }
        fn rolls(&self) -> u32 {
            4
        }
        fn with_replacement(&self) -> bool {
            self.replace
        }
    }

    #[test]
    fn guaranteed_loot_comes_first_and_distinct_draws_stop_at_exhaustion() {
        let chest = Chest {
            items: vec![
                LootEntry::weighted('a', u32::MAX, 1..=1),
                LootEntry::weighted('b', u32::MAX, 2..=2),
                LootEntry::weighted('c', 0, 5..=5),
                LootEntry::guaranteed('d', 3..=4),
                LootEntry::guaranteed('e', 0..=0),
                LootEntry::guaranteed('f', RangeInclusive::new(8, 2)),
            ],
            replace: false,
        };
        let mut seen = [false; 2];
        for seed in 0..32 {
            let mut rng = Rng::new(seed);
            let awards = roll_loot(&chest, &mut rng);
            assert_eq!(awards, roll_loot(&chest, &mut Rng::new(seed)));
            assert_eq!(awards[0].0, &'d');
            seen[(awards[0].1 - 3) as usize] = true;
            let mut draws = awards[1..].to_vec();
            draws.sort_unstable();
            assert_eq!(draws, [(&'a', 1), (&'b', 2)]);
        }
        assert_eq!(seen, [true, true]);
    }

    #[test]
    fn weights_partition_the_draw_and_replacement_allows_repeats() {
        let chest = Chest {
            items: vec![LootEntry::weighted('a', 2, 1..=1), LootEntry::weighted('b', 1, 1..=1)],
            replace: true,
        };
        let mut expected = Rng::new(11);
        let mut actual = expected.clone();
        for _ in 0..10 {
            let draws = roll_loot(&chest, &mut actual);
            assert_eq!(draws.len(), 4);
            for draw in draws {
                // There are exactly three equal buckets in the nonzero u64 range.
                let id = if expected.next_u64().is_multiple_of(3) { &'b' } else { &'a' };
                assert_eq!(draw, (id, 1));
            }
        }
    }
}
