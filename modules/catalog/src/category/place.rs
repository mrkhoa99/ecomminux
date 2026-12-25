//! Places in an ordered list. They have free space between them, so that one thing can move without a
//! change of the others.

/// The space between two places at the end of a list. There is room for 8 million of them.
pub(crate) const SPACE: i64 = 1 << 40;

/// `count` new places between two others, with at least `space` between them. `None` as a neighbour
/// is the start or the end of the list. The answer is `None` if there is no room.
pub(crate) fn between(
    before: Option<i64>,
    after: Option<i64>,
    count: usize,
    space: i64,
) -> Option<Vec<i64>> {
    let count = i128::try_from(count).ok()?;
    let normal = i128::from(SPACE);
    let (start, step) = match (before.map(i128::from), after.map(i128::from)) {
        (None, None) => (-normal, normal),
        (Some(before), None) => (before, normal),
        (None, Some(after)) => (after - normal * (count + 1), normal),
        (Some(before), Some(after)) => (before, (after - before) / (count + 1)),
    };
    if step < i128::from(space.max(1)) {
        return None;
    }
    (1..=count)
        .map(|n| i64::try_from(start + step * n).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_places_are_between_the_neighbours() {
        assert_eq!(between(None, None, 2, 1), Some(vec![0, SPACE]));
        assert_eq!(between(Some(5), None, 1, 1), Some(vec![5 + SPACE]));
        let first = vec![5 - 2 * SPACE, 5 - SPACE];
        assert_eq!(between(None, Some(5), 2, 1), Some(first));
        assert_eq!(between(Some(0), Some(4), 3, 1), Some(vec![1, 2, 3]));
        assert_eq!(between(Some(0), Some(4), 1, 1), Some(vec![2]));
    }

    #[test]
    fn a_full_space_is_noticed() {
        assert_eq!(between(Some(0), Some(4), 4, 1), None);
        assert_eq!(between(Some(0), Some(1), 1, 1), None);
        assert_eq!(between(Some(0), Some(100), 9, 11), None);
        assert_eq!(between(Some(i64::MAX - 5), None, 1, 1), None);
        assert_eq!(between(None, Some(i64::MIN + 5), 1, 1), None);
        let all = between(Some(i64::MIN), Some(i64::MAX), 1, 1);
        assert_eq!(all, Some(vec![-1]));
    }
}
