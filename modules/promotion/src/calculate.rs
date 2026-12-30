//! The discounts of a cart. No database and no clock here, so the same input always gives the same discounts.

use std::collections::HashSet;

use ecomminux_kernel::money::{Amount, Currency, MoneyError, Rate, Rounding, UnitPrice};
use schemars::JsonSchema;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// A line of the cart that has a price.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub(crate) struct Line {
    pub(crate) product: i64,
    /// Also those above.
    pub(crate) categories: HashSet<i64>,
    pub(crate) price: UnitPrice,
    pub(crate) quantity: u32,
    /// Before any discount.
    pub(crate) total: Amount,
}

/// What a promotion takes off. The order is the one in which they count.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Kind {
    /// Of each `buy` + `free` pieces, `free` cost nothing.
    Pieces {
        buy: u32,
        free: u32,
    },
    /// Saved in millionths, so 100,000 is 10%.
    #[serde(serialize_with = "to_millionths", deserialize_with = "from_millionths")]
    #[schemars(with = "i64")]
    Percent(Rate),
    Amount(Amount),
}

fn to_millionths<S: Serializer>(rate: &Rate, to: S) -> Result<S::Ok, S::Error> {
    to.serialize_i64(rate.millionths())
}

fn from_millionths<'de, D: Deserializer<'de>>(from: D) -> Result<Rate, D::Error> {
    i64::deserialize(from).map(Rate::from_millionths)
}

impl Kind {
    const fn rank(self) -> u8 {
        match self {
            Self::Pieces { .. } => 0,
            Self::Percent(_) => 1,
            Self::Amount(_) => 2,
        }
    }
}

/// A promotion that is running.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub(crate) struct Running {
    pub(crate) id: i64,
    pub(crate) name: String,
    pub(crate) kind: Kind,
    /// Staff have named no products and no categories.
    pub(crate) for_all: bool,
    pub(crate) products: Vec<i64>,
    pub(crate) categories: Vec<i64>,
    pub(crate) minimum: Option<Amount>,
    pub(crate) most: Option<Amount>,
    pub(crate) combines: bool,
}

impl Running {
    fn fits(&self, line: &Line) -> bool {
        self.for_all
            || self.products.contains(&line.product)
            || self
                .categories
                .iter()
                .any(|id| line.categories.contains(id))
    }
}

/// Why a running promotion does not count.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum NotUsed {
    /// The cart has none of its products.
    NoProducts,
    /// Its products cost less than its minimum.
    BelowMinimum,
    TooFewPieces,
    /// Its products cost nothing any more, or the discount is less than the smallest coin.
    NothingLeft,
    /// It cannot be combined with what counts.
    AnotherIsBetter,
}

/// What one promotion takes off, for each line in the order of the cart.
pub(crate) struct Taken<'a> {
    pub(crate) promotion: &'a Running,
    pub(crate) amount: Amount,
    pub(crate) parts: Vec<Amount>,
}

pub(crate) struct Calculated<'a> {
    /// In the order in which they count.
    pub(crate) taken: Vec<Taken<'a>>,
    /// In the order of their IDs.
    pub(crate) others: Vec<(&'a Running, NotUsed)>,
}

/// What a line still costs.
#[derive(Clone, Copy)]
struct Rest {
    left: i64,
    /// Pieces that no promotion has made free.
    pieces: u32,
}

struct Cart<'a> {
    currency: Currency,
    lines: &'a [Line],
    rest: Vec<Rest>,
}

type Outcome = Result<(Amount, Vec<Amount>), NotUsed>;

impl<'a> Cart<'a> {
    fn new(currency: Currency, lines: &'a [Line]) -> Self {
        let rest = lines.iter().map(|line| Rest {
            left: line.total.minor(),
            pieces: line.quantity,
        });
        let rest = rest.collect();
        Self {
            currency,
            lines,
            rest,
        }
    }

    /// Takes the discount of one promotion off. If there is none, nothing changes.
    fn take(&mut self, promotion: &Running) -> Result<Outcome, MoneyError> {
        let mut own: Vec<_> = (0..self.lines.len()).collect();
        own.retain(|line| promotion.fits(&self.lines[*line]));
        if own.is_empty() {
            return Ok(Err(NotUsed::NoProducts));
        }
        let totals = own.iter().map(|line| self.lines[*line].total);
        let value = Amount::sum(self.currency, totals)?;
        if let Some(minimum) = promotion.minimum
            && value.compare(minimum)?.is_lt()
        {
            return Ok(Err(NotUsed::BelowMinimum));
        }
        own.retain(|line| self.rest[*line].left > 0);
        if own.is_empty() {
            return Ok(Err(NotUsed::NothingLeft));
        }
        let mut rest = self.rest.clone();
        // How a discount is split, and what it is before the limit.
        let (weights, wanted) = match promotion.kind {
            Kind::Pieces { buy, free } => {
                let Some(worth) = self.free_pieces(own, buy, free, &mut rest)? else {
                    return Ok(Err(NotUsed::TooFewPieces));
                };
                let whole = self.sum(&worth)?;
                (worth, whole)
            }
            Kind::Percent(rate) => {
                let left = self.left(&own);
                let whole = self.sum(&left)?;
                (left, whole.percentage(rate, Rounding::default())?)
            }
            Kind::Amount(amount) => {
                let left = self.left(&own);
                let whole = self.sum(&left)?;
                let is_less = whole.compare(amount)?.is_lt();
                (left, if is_less { whole } else { amount })
            }
        };
        let amount = match promotion.most {
            Some(most) if wanted.compare(most)?.is_gt() => most,
            _ => wanted,
        };
        if amount.minor() <= 0 {
            return Ok(Err(NotUsed::NothingLeft));
        }
        let weights: Vec<_> = weights.into_iter().map(i64::unsigned_abs).collect();
        // The whole is not more than all weights, so no part is more than its own.
        let parts = amount.split_by(&weights)?;
        for (rest, part) in rest.iter_mut().zip(&parts) {
            rest.left -= part.minor();
        }
        self.rest = rest;
        Ok(Ok((amount, parts)))
    }

    /// What each of these lines still costs, and zero for the others.
    fn left(&self, own: &[usize]) -> Vec<i64> {
        let mut left = vec![0; self.lines.len()];
        for line in own {
            left[*line] = self.rest[*line].left;
        }
        left
    }

    fn sum(&self, minor: &[i64]) -> Result<Amount, MoneyError> {
        let amounts = minor.iter();
        let amounts = amounts.map(|minor| Amount::from_minor(*minor, self.currency));
        Amount::sum(self.currency, amounts)
    }

    /// Makes the cheapest pieces of these lines free. Gives what they are worth on each line, and `None` if there are too few.
    fn free_pieces(
        &self,
        mut own: Vec<usize>,
        buy: u32,
        free: u32,
        rest: &mut [Rest],
    ) -> Result<Option<Vec<i64>>, MoneyError> {
        let pieces: u64 = own.iter().map(|line| u64::from(rest[*line].pieces)).sum();
        let group = u64::from(buy) + u64::from(free);
        let mut free = pieces / group * u64::from(free);
        if free == 0 {
            return Ok(None);
        }
        own.sort_by_key(|line| self.lines[*line].price.micros());
        let mut worth = vec![0; self.lines.len()];
        for line in own {
            let price = self.lines[line].price;
            let cost = |pieces: u32| price.total(i64::from(pieces), Rounding::default());
            let before = rest[line].pieces;
            let gone = u32::try_from(free).unwrap_or(u32::MAX).min(before);
            rest[line].pieces = before - gone;
            free -= u64::from(gone);
            // Buyers pay exactly what the other pieces cost.
            worth[line] = cost(before)?.subtract(cost(before - gone)?)?.minor();
        }
        Ok(Some(worth))
    }
}

/// Either all promotions count that can be combined, or a single other one, whichever takes off more.
///
/// The totals of all lines together must fit in an [`Amount`]. Then there is no error.
pub(crate) fn calculate<'a>(
    currency: Currency,
    lines: &[Line],
    running: &'a [Running],
) -> Result<Calculated<'a>, MoneyError> {
    let mut running: Vec<_> = running.iter().collect();
    running.sort_by_key(|promotion| (promotion.kind.rank(), promotion.id));
    let mut others = Vec::new();

    let mut together = Vec::new();
    let mut cart = Cart::new(currency, lines);
    for promotion in running.iter().filter(|promotion| promotion.combines) {
        match cart.take(promotion)? {
            Ok((amount, parts)) => together.push(Taken {
                promotion,
                amount,
                parts,
            }),
            Err(reason) => others.push((*promotion, reason)),
        }
    }
    let sum = Amount::sum(currency, together.iter().map(|taken| taken.amount))?;

    let mut best: Option<Taken<'_>> = None;
    for promotion in running.iter().filter(|promotion| !promotion.combines) {
        let (amount, parts) = match Cart::new(currency, lines).take(promotion)? {
            Ok(taken) => taken,
            Err(reason) => {
                others.push((promotion, reason));
                continue;
            }
        };
        let place = |taken: &Taken<'_>| (-taken.amount.minor(), taken.promotion.id);
        let taken = Taken {
            promotion,
            amount,
            parts,
        };
        let is_better = best.as_ref().is_none_or(|best| place(&taken) < place(best));
        let loser = if is_better {
            best.replace(taken)
        } else {
            Some(taken)
        };
        others.extend(loser.map(|loser| (loser.promotion, NotUsed::AnotherIsBetter)));
    }

    let taken = match best {
        Some(best) if best.amount.compare(sum)?.is_gt() => {
            // None of the others counts, so each has the reason that it would have without them.
            others.retain(|(promotion, _)| !promotion.combines);
            for promotion in running.iter().filter(|promotion| promotion.combines) {
                let reason = Cart::new(currency, lines).take(promotion)?.err();
                others.push((promotion, reason.unwrap_or(NotUsed::AnotherIsBetter)));
            }
            vec![best]
        }
        best => {
            others.extend(best.map(|best| (best.promotion, NotUsed::AnotherIsBetter)));
            together
        }
    };
    others.sort_by_key(|(promotion, _)| promotion.id);
    Ok(Calculated { taken, others })
}
