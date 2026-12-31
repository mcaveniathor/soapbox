/// One change to a numeric stat. Percentages use percentage points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Modifier {
    /// Add a fixed amount before applying percentages.
    Flat(f32),
    /// Sum with other percentages. A value of 25 adds one quarter.
    Percent(f32),
    /// Multiply after percentages. A factor of 0.5 halves the result.
    Multiply(f32),
}

/// A change supplied by an item, active effect or other game state.
pub trait StatModifier {
    /// Which stat changes, often a game enum.
    type Stat: Eq;
    /// The affected stat.
    fn stat(&self) -> Self::Stat;
    /// The change to apply.
    fn modifier(&self) -> Modifier;
}

/// Compute `(base + flats) * (1 + percentages / 100) * multipliers`,
/// then clamp to inclusive limits. Ignore nonfinite modifiers. Supply
/// modifiers in stable order for identical floating point rounding.
/// Invalid limits, an invalid base or an indeterminate result give zero.
pub fn modified_stat<'a, M: StatModifier + 'a>(
    stat: M::Stat,
    base: f32,
    modifiers: impl IntoIterator<Item = &'a M>,
    limits: std::ops::RangeInclusive<f32>,
) -> f32 {
    let (lo, hi) = limits.into_inner();
    if !base.is_finite() || !lo.is_finite() || !hi.is_finite() || lo > hi {
        return 0.;
    }
    let (mut flat, mut percent, mut factor) = (0_f64, 0_f64, 1_f64);
    for m in modifiers.into_iter().filter(|m| m.stat() == stat) {
        match m.modifier() {
            Modifier::Flat(v) if v.is_finite() => flat += f64::from(v),
            Modifier::Percent(v) if v.is_finite() => percent += f64::from(v),
            Modifier::Multiply(v) if v.is_finite() => factor *= f64::from(v),
            _ => {}
        }
    }
    let value = ((f64::from(base) + flat) * (1. + percent / 100.) * factor) as f32;
    if value.is_nan() { 0. } else { value.clamp(lo, hi) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Modifier::*;

    struct Bonus(char, Modifier);

    impl StatModifier for Bonus {
        type Stat = char;
        fn stat(&self) -> char {
            self.0
        }
        fn modifier(&self) -> Modifier {
            self.1
        }
    }

    #[test]
    fn flat_then_summed_percent_then_factors_then_limits() {
        let bonuses = [
            Bonus('a', Multiply(2.)),
            Bonus('a', Percent(50.)),
            Bonus('b', Flat(-7.)),
            Bonus('a', Flat(4.)),
            Bonus('a', Percent(-25.)),
            Bonus('a', Multiply(1.5)),
            Bonus('a', Flat(f32::NAN)),
        ];
        assert_eq!(modified_stat('a', 8., &bonuses, 0.0..=100.), 45.);
        assert_eq!(modified_stat('a', 8., bonuses.iter().rev(), 0.0..=40.), 40.);
        assert_eq!(modified_stat('b', 5., &bonuses, -1.0..=100.), -1.);
        assert_eq!(modified_stat('c', 5., &bonuses, 0.0..=10.), 5.);
        assert_eq!(modified_stat('a', 8., &bonuses, 5.0..=5.), 5.);
        let reversed = std::ops::RangeInclusive::new(9., 2.);
        assert_eq!(modified_stat('a', 8., &bonuses, reversed), 0.);
        assert_eq!(modified_stat('a', f32::NAN, &bonuses, 1.0..=10.), 0.);
        assert_eq!(modified_stat('a', 1., &bonuses, 0.0..=f32::INFINITY), 0.);
    }
}
