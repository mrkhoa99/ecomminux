use super::MoneyError;

/// What to do with a result that is between two amounts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Rounding {
    /// To the nearest. A half goes away from zero: 0.125 becomes 0.13, and -0.125 becomes -0.13.
    #[default]
    HalfAwayFromZero,
    /// To the nearest. A half goes to the even neighbour: 0.125 becomes 0.12, and 0.375 becomes 0.38.
    HalfEven,
    /// Cuts off the rest: 0.129 becomes 0.12.
    TowardZero,
}

impl Rounding {
    /// `number / divisor` as a whole number. This is the only place in the platform that rounds
    /// money. `divisor` is a power of ten chosen by the caller, so it is never zero.
    pub(super) fn divide(self, number: i128, divisor: i128) -> Result<i64, MoneyError> {
        let cut = number / divisor;
        let twice_rest = (number % divisor).unsigned_abs() * 2;
        let half = twice_rest.cmp(&divisor.unsigned_abs());
        let away = match self {
            Self::HalfAwayFromZero => half.is_ge(),
            Self::HalfEven => half.is_gt() || (half.is_eq() && cut % 2 != 0),
            Self::TowardZero => false,
        };
        let result = if away { cut + number.signum() } else { cut };
        i64::try_from(result).map_err(|_| MoneyError::TooLarge)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_rule_rounds_as_described() {
        for (number, away, even, cut) in [
            (124, 12, 12, 12),
            (125, 13, 12, 12),
            (126, 13, 13, 12),
            (135, 14, 14, 13),
            (130, 13, 13, 13),
            (4, 0, 0, 0),
            (5, 1, 0, 0),
            (0, 0, 0, 0),
        ] {
            for sign in [1, -1] {
                let divide = |rule: Rounding| rule.divide(sign * number, 10).unwrap();
                let sign = sign as i64;
                assert_eq!(divide(Rounding::HalfAwayFromZero), sign * away, "{number}");
                assert_eq!(divide(Rounding::HalfEven), sign * even, "{number}");
                assert_eq!(divide(Rounding::TowardZero), sign * cut, "{number}");
            }
        }
    }

    #[test]
    fn a_result_that_does_not_fit_is_refused() {
        let largest = i128::from(i64::MAX) * 10;
        let rule = Rounding::default();
        assert_eq!(rule.divide(largest + 4, 10), Ok(i64::MAX));
        assert_eq!(rule.divide(largest + 5, 10), Err(MoneyError::TooLarge));
    }
}
