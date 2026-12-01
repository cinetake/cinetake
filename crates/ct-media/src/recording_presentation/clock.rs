use std::cmp::Ordering;

use ct_model::{Time, time::TICKS_PER_SECOND};

use super::{Result, uncertain};

/// Reduced seconds. Rounding happens only after subtracting the common origin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Clock {
    n: i128,
    d: i128,
}

impl Clock {
    pub(super) fn new(n: i128, d: i128) -> Result<Self> {
        if d <= 0 || n == i128::MIN {
            return Err(uncertain("invalid rational clock"));
        }
        let gcd = gcd(n.abs(), d);
        Ok(Self {
            n: n / gcd,
            d: d / gcd,
        })
    }

    pub(super) fn timestamp(value: i64, base: ffmpeg_next::Rational) -> Result<Self> {
        if base.0 <= 0 || base.1 <= 0 {
            return Err(uncertain("invalid stream time base"));
        }
        Self::new(i128::from(value) * i128::from(base.0), i128::from(base.1))
    }

    pub(super) fn add(self, other: Self) -> Result<Self> {
        let g = gcd(self.d, other.d);
        let a = self.n.checked_mul(other.d / g);
        let b = other.n.checked_mul(self.d / g);
        let n = a.and_then(|a| b.and_then(|b| a.checked_add(b)));
        let d = self.d.checked_mul(other.d / g);
        Self::new(
            n.ok_or_else(|| uncertain("clock addition overflow"))?,
            d.ok_or_else(|| uncertain("clock denominator overflow"))?,
        )
    }

    pub(super) fn sub(self, other: Self) -> Result<Self> {
        self.add(Self::new(-other.n, other.d)?)
    }

    pub(super) fn compare(self, other: Self) -> Result<Ordering> {
        let g = gcd(self.d, other.d);
        let a = self
            .n
            .checked_mul(other.d / g)
            .ok_or_else(|| uncertain("clock comparison overflow"))?;
        let b = other
            .n
            .checked_mul(self.d / g)
            .ok_or_else(|| uncertain("clock comparison overflow"))?;
        Ok(a.cmp(&b))
    }

    pub(super) fn min(self, other: Self) -> Result<Self> {
        Ok(if self.compare(other)? == Ordering::Greater {
            other
        } else {
            self
        })
    }

    pub(super) fn max(self, other: Self) -> Result<Self> {
        Ok(if self.compare(other)? == Ordering::Less {
            other
        } else {
            self
        })
    }

    pub(super) fn exact_samples(self, rate: u32) -> Result<i64> {
        let n = self
            .n
            .checked_mul(i128::from(rate))
            .ok_or_else(|| uncertain("sample clock overflow"))?;
        if n % self.d != 0 {
            return Err(uncertain(
                "presentation boundary is not on the audio sample grid",
            ));
        }
        i64::try_from(n / self.d).map_err(|_| uncertain("sample position overflow"))
    }

    pub(super) fn ticks(self) -> Result<Time> {
        let n = self
            .n
            .checked_mul(i128::from(TICKS_PER_SECOND))
            .ok_or_else(|| uncertain("tick conversion overflow"))?;
        let q = n.div_euclid(self.d);
        let r = n.rem_euclid(self.d);
        let twice = r
            .checked_mul(2)
            .ok_or_else(|| uncertain("rounding overflow"))?;
        let up = twice > self.d || (twice == self.d && q % 2 != 0);
        let rounded = q
            .checked_add(i128::from(up))
            .ok_or_else(|| uncertain("rounded clock overflow"))?;
        Ok(Time(
            i64::try_from(rounded).map_err(|_| uncertain("clock does not fit Time"))?,
        ))
    }
}

fn gcd(mut a: i128, mut b: i128) -> i128 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ties_even_and_common_origin_are_not_two_independent_roundings() {
        let half_tick = Clock::new(1, 2 * i128::from(TICKS_PER_SECOND)).unwrap();
        assert_eq!(half_tick.ticks().unwrap(), Time(0));
        assert_eq!(
            Clock::new(3, 2 * i128::from(TICKS_PER_SECOND))
                .unwrap()
                .ticks()
                .unwrap(),
            Time(2)
        );
        assert_eq!(
            Clock::new(-3, 2 * i128::from(TICKS_PER_SECOND))
                .unwrap()
                .ticks()
                .unwrap(),
            Time(-2)
        );
        let later = Clock::new(2, i128::from(TICKS_PER_SECOND)).unwrap();
        assert_eq!(later.sub(half_tick).unwrap().ticks().unwrap(), Time(2));
        assert!(Clock::new(1, 1000).unwrap().exact_samples(44_100).is_err());
        assert_eq!(
            Clock::new(1, 1000).unwrap().exact_samples(48_000).unwrap(),
            48
        );
    }
}
