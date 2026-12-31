//! Exact numbers. Money is never held as a floating point number.

use std::fmt;

/// `digits` divided by ten, `places` times. Always in the shortest form, so equal numbers are equal.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Decimal {
    digits: i128,
    places: u8,
}

impl Decimal {
    pub(crate) const ZERO: Self = Self {
        digits: 0,
        places: 0,
    };

    pub(crate) fn new(digits: i128, places: u8) -> Self {
        let mut number = Self { digits, places };
        while number.places > 0 && number.digits % 10 == 0 {
            number.digits /= 10;
            number.places -= 1;
        }
        number
    }

    /// The number is `digits() / 10^places()`.
    pub fn digits(self) -> i128 {
        self.digits
    }

    pub fn places(self) -> u8 {
        self.places
    }

    /// In paise or cents. `None` if it has a smaller part than that.
    pub fn hundredths(self) -> Option<i128> {
        let missing = 2_u8.checked_sub(self.places)?;
        self.digits.checked_mul(10_i128.pow(missing.into()))
    }

    pub(crate) fn times(self, factor: i128) -> Option<Self> {
        Some(Self::new(self.digits.checked_mul(factor)?, self.places))
    }

    pub(crate) fn hundredth(self) -> Self {
        Self::new(self.digits, self.places + 2)
    }

    pub(crate) fn plus(self, other: Self) -> Option<Self> {
        let places = self.places.max(other.places);
        let raise = |number: Self| {
            let factor = 10_i128.checked_pow(u32::from(places - number.places))?;
            number.digits.checked_mul(factor)
        };
        Some(Self::new(raise(self)?.checked_add(raise(other)?)?, places))
    }

    pub(crate) fn negative(self) -> Self {
        Self {
            digits: -self.digits,
            places: self.places,
        }
    }

    pub(crate) fn less_than(self, other: Self) -> bool {
        other
            .plus(self.negative())
            .is_some_and(|difference| difference.digits > 0)
    }

    pub(crate) fn is_whole(self) -> bool {
        self.places == 0
    }
}

/// Without separators: `1234567.5`.
impl fmt::Display for Decimal {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sign = if self.digits < 0 { "-" } else { "" };
        let digits = self.digits.unsigned_abs();
        if self.places == 0 {
            return write!(formatter, "{sign}{digits}");
        }
        let scale = 10_u128.pow(self.places.into());
        let width = usize::from(self.places);
        write!(
            formatter,
            "{sign}{}.{:0width$}",
            digits / scale,
            digits % scale
        )
    }
}

/// Leaves the number out.
impl fmt::Debug for Decimal {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Decimal")
    }
}
