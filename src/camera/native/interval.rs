use super::PreviewFrameInterval;
use std::cmp::Ordering;

/// V4L2 represents the interval as seconds per frame.
#[derive(Clone, Copy, Debug)]
pub(super) struct Interval(u32, u32);

impl Interval {
    pub(super) const TARGET: Self = Self(1, 30);

    pub(super) fn read(words: &[u32]) -> Option<Self> {
        let &[numerator, denominator] = words.first_chunk::<2>()?;
        (numerator != 0 && denominator != 0).then_some(Self(numerator, denominator))
    }

    pub(super) fn words(self) -> [u32; 2] {
        [self.0, self.1]
    }

    pub(super) fn requested(value: PreviewFrameInterval) -> Option<Self> {
        Self::read(&[value.numerator, value.denominator])
    }

    pub(super) fn canonical(self) -> PreviewFrameInterval {
        let (mut a, mut b) = (self.0, self.1);
        while b != 0 {
            (a, b) = (b, a % b);
        }
        PreviewFrameInterval {
            numerator: self.0 / a,
            denominator: self.1 / a,
        }
    }

    fn steps_to(self, end: Self, step: Self) -> Option<(u128, u128)> {
        if end.cmp(self).is_lt() {
            return None;
        }
        let difference =
            u128::from(end.0) * u128::from(self.1) - u128::from(self.0) * u128::from(end.1);
        let numerator = difference * u128::from(step.1);
        let denominator = u128::from(end.1) * u128::from(self.1) * u128::from(step.0);
        Some((numerator / denominator, numerator % denominator))
    }

    pub(super) fn in_range(self, min: Self, max: Self, step: Option<Self>) -> bool {
        self.cmp(min).is_ge()
            && self.cmp(max).is_le()
            && step.is_none_or(|step| {
                min.steps_to(self, step)
                    .is_some_and(|(_, remainder)| remainder == 0)
            })
    }

    pub(super) fn range_choices(min: Self, max: Self, step: Option<Self>) -> Option<Vec<Self>> {
        let preferred = Self::within_range(min, max, step)?;
        let last = match step {
            Some(step) => min.add_steps(step, min.steps_to(max, step)?.0),
            None => Some(max),
        };
        // Bounded representative choices for ranged descriptors, all on the
        // driver's interval grid. Discrete and fractional modes are kept exact.
        let mut choices = vec![min, preferred];
        choices.extend(last);
        for fps in [5, 10, 15, 20, 24, 25, 30, 48, 50, 60, 90, 120, 144, 240] {
            let rate = Self(1, fps);
            if rate.in_range(min, max, step) {
                choices.push(rate);
            }
        }
        Some(choices)
    }

    pub(super) fn cmp(self, other: Self) -> Ordering {
        (u64::from(self.0) * u64::from(other.1)).cmp(&(u64::from(other.0) * u64::from(self.1)))
    }

    pub(super) fn preference(self, other: Self) -> Ordering {
        let distance =
            |interval: Self| u128::from(u64::from(interval.1).abs_diff(30 * u64::from(interval.0)));
        (distance(self) * u128::from(other.0))
            .cmp(&(distance(other) * u128::from(self.0)))
            // At the same distance from 30 fps, prefer the lower frame rate.
            .then_with(|| other.cmp(self))
    }

    pub(super) fn within_range(min: Self, max: Self, step: Option<Self>) -> Option<Self> {
        if min.cmp(max).is_gt() {
            return None;
        }
        let target = if Self::TARGET.cmp(min).is_lt() {
            min
        } else if Self::TARGET.cmp(max).is_gt() {
            max
        } else {
            Self::TARGET
        };
        let Some(step) = step else {
            return Some(target);
        };
        let lower = min.steps_to(target, step)?.0;
        let last = min.steps_to(max, step)?.0;
        // Only construct in-range rationals. A representable minimum is always
        // available even if a very fine step produces unrepresentable fractions.
        [Some(lower), (lower < last).then_some(lower + 1), Some(0)]
            .into_iter()
            .flatten()
            .filter_map(|index| min.add_steps(step, index))
            .min_by(|a, b| a.preference(*b))
    }

    fn add_steps(self, step: Self, index: u128) -> Option<Self> {
        let mut numerator = u128::from(self.0) * u128::from(step.1)
            + index * u128::from(step.0) * u128::from(self.1);
        let mut denominator = u128::from(self.1) * u128::from(step.1);
        let (mut a, mut b) = (numerator, denominator);
        while b != 0 {
            (a, b) = (b, a % b);
        }
        numerator /= a;
        denominator /= a;
        Some(Self(
            numerator.try_into().ok()?,
            denominator.try_into().ok()?,
        ))
    }
}
