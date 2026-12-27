//! Which location sends what. No database here.

use std::collections::HashMap;

use crate::store::Place;

/// Pieces of a variant at a location.
pub(crate) type Pieces = (Place, i64);

/// The place of a line, and how many are available.
pub(crate) type Missing = (usize, i64);

/// `lines` are variants with the wanted pieces, and each variant is there once. `locations` has the first choice first. `free` has
/// what nobody has reserved.
///
/// Gives what to take from where, or the place of each line that is not available, with what is.
pub(crate) fn allocate(
    lines: &[(i64, i64)],
    locations: &[i64],
    free: &HashMap<Place, i64>,
) -> Result<Vec<Pieces>, Vec<Missing>> {
    let at = |variant: i64, location: i64| free.get(&(variant, location)).copied().unwrap_or(0);
    let missing = lines
        .iter()
        .enumerate()
        .filter_map(|(number, (variant, wanted))| {
            let all: i64 = locations
                .iter()
                .map(|location| at(*variant, *location))
                .sum();
            (all < *wanted).then_some((number, all))
        });
    let missing: Vec<_> = missing.collect();
    if !missing.is_empty() {
        return Err(missing);
    }
    // One parcel, if a location has the whole order.
    let has_all = |location: &&i64| {
        let mut lines = lines.iter();
        lines.all(|(variant, wanted)| at(*variant, **location) >= *wanted)
    };
    if let Some(location) = locations.iter().find(has_all) {
        let lines = lines.iter();
        return Ok(lines
            .map(|(variant, wanted)| ((*variant, *location), *wanted))
            .collect());
    }
    let mut taken = Vec::new();
    for (variant, wanted) in lines {
        let has_line = |location: &&i64| at(*variant, **location) >= *wanted;
        if let Some(location) = locations.iter().find(has_line) {
            taken.push(((*variant, *location), *wanted));
            continue;
        }
        let mut left = *wanted;
        for location in locations {
            let some = at(*variant, *location).min(left);
            if some > 0 {
                taken.push(((*variant, *location), some));
                left -= some;
            }
        }
    }
    Ok(taken)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Dice(u64);

    impl Dice {
        /// From 0 to `sides` - 1.
        fn roll(&mut self, sides: i64) -> i64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            i64::try_from(self.0 % sides.unsigned_abs()).unwrap_or(0)
        }
    }

    /// The spec, word for word: one piece after the other, and nothing clever.
    fn simple(
        lines: &[(i64, i64)],
        locations: &[i64],
        free: &HashMap<Place, i64>,
    ) -> Result<Vec<Pieces>, Vec<Missing>> {
        // Each piece on a shelf that the market can use, the first location first.
        let pieces = |variant: i64| {
            let mut shelf = Vec::new();
            for location in locations {
                for _ in 0..*free.get(&(variant, *location)).unwrap_or(&0) {
                    shelf.push(*location);
                }
            }
            shelf
        };
        let count = |variant: i64, location: i64| {
            let all = pieces(variant).into_iter();
            i64::try_from(all.filter(|one| *one == location).count()).unwrap_or(0)
        };
        let mut missing = Vec::new();
        for (number, (variant, wanted)) in lines.iter().enumerate() {
            let all = i64::try_from(pieces(*variant).len()).unwrap_or(0);
            if all < *wanted {
                missing.push((number, all));
            }
        }
        if !missing.is_empty() {
            return Err(missing);
        }
        let mut whole = None;
        for location in locations.iter().rev() {
            let short = lines
                .iter()
                .filter(|(v, wanted)| count(*v, *location) < *wanted);
            if short.count() == 0 {
                whole = Some(*location);
            }
        }
        let mut taken: Vec<Pieces> = Vec::new();
        for (variant, wanted) in lines {
            let mut one = whole;
            if one.is_none() {
                for location in locations.iter().rev() {
                    if count(*variant, *location) >= *wanted {
                        one = Some(*location);
                    }
                }
            }
            for piece in pieces(*variant).into_iter().zip(0..*wanted) {
                let place = (*variant, one.unwrap_or(piece.0));
                match taken.iter_mut().find(|(known, _)| *known == place) {
                    Some((_, number)) => *number += 1,
                    None => taken.push((place, 1)),
                }
            }
        }
        Ok(taken)
    }

    /// SC-003.
    #[test]
    fn random_orders_are_sent_as_in_the_simple_calculation() {
        let mut dice = Dice(0x9e37_79b9_7f4a_7c15);
        // Refused, one parcel, more than one, and split lines.
        let mut kinds = [0; 4];
        for _ in 0..20_000 {
            let mut locations: Vec<_> = (1..=1 + dice.roll(5)).collect();
            for place in 0..locations.len() {
                let other = usize::try_from(dice.roll(5)).unwrap_or(0) % locations.len();
                locations.swap(place, other);
            }
            // Some are not of this market.
            let elsewhere = dice.roll(2);
            let mut free = HashMap::new();
            let most = 2 + dice.roll(8);
            for variant in 1..=5 {
                for location in 1..=6 {
                    if dice.roll(5) > 0 {
                        free.insert((variant, location), dice.roll(most));
                    }
                }
            }
            if elsewhere == 1 && locations.len() > 1 {
                locations.pop();
            }
            let lines: Vec<_> = (1..=1 + dice.roll(5))
                .map(|variant| (variant, 1 + dice.roll(most)))
                .collect();
            let found = allocate(&lines, &locations, &free);
            assert_eq!(
                found,
                simple(&lines, &locations, &free),
                "{lines:?} {locations:?} {free:?}"
            );
            let kind = found.map_or(0, |taken| {
                let first = taken[0].0.1;
                match taken.iter().all(|((_, location), _)| *location == first) {
                    true => 1,
                    false if taken.len() == lines.len() => 2,
                    false => 3,
                }
            });
            kinds[kind] += 1;
        }
        assert!(kinds.iter().all(|number| *number > 1000), "{kinds:?}");
    }
}
