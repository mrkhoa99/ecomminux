//! The tree of categories in memory. The database is only in `store`.

pub(crate) mod place;
pub(crate) mod store;

use std::collections::{HashMap, HashSet};

use ecomminux_kernel::command::Version;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::product::{Found, key};
use place::{SPACE, between};

/// The most levels. A category at the top is on level 1.
const MOST_LEVELS: usize = 10;

/// Where to put something in an ordered list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Position {
    First,
    Last,
}

/// Both ways to name a place in a request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Target {
    First,
    Last,
    After(i64),
}

impl Target {
    /// `None` if the request does not say.
    pub(crate) fn read(
        position: Option<Position>,
        after: Option<i64>,
        found: &mut Found,
    ) -> Option<Self> {
        if position.is_some() && after.is_some() {
            found.add("after", "invalid", "Send only one of position and after");
        }
        let position = position.map(|position| match position {
            Position::First => Self::First,
            Position::Last => Self::Last,
        });
        after.map(Self::After).or(position)
    }
}

/// A category without its description.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Node {
    pub(crate) id: i64,
    pub(crate) version: Version,
    pub(crate) parent: Option<i64>,
    pub(crate) place: i64,
    pub(crate) name: String,
    pub(crate) visible: bool,
}

pub(crate) struct Tree {
    nodes: HashMap<i64, Node>,
    /// In their order. `None` is the top.
    inside: HashMap<Option<i64>, Vec<i64>>,
}

/// A category as the tree shows it.
pub(crate) struct Shown<'a> {
    pub(crate) node: &'a Node,
    pub(crate) level: u32,
    /// It is visible, and so are all above it.
    pub(crate) shown: bool,
}

/// The place for a category, and new places for its neighbours if there was no room.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Spot {
    pub(crate) place: i64,
    pub(crate) others: Vec<(i64, i64)>,
}

impl Tree {
    pub(crate) fn new(mut list: Vec<Node>) -> Self {
        list.sort_by_key(|node| (node.place, node.id));
        let mut inside: HashMap<_, Vec<_>> = HashMap::new();
        for node in &list {
            inside.entry(node.parent).or_default().push(node.id);
        }
        let nodes = list.into_iter().map(|node| (node.id, node)).collect();
        Self { nodes, inside }
    }

    pub(crate) fn len(&self) -> usize {
        self.nodes.len()
    }

    pub(crate) fn get(&self, id: i64) -> Option<&Node> {
        self.nodes.get(&id)
    }

    /// Those directly inside, in their order.
    pub(crate) fn inside(&self, parent: Option<i64>) -> &[i64] {
        self.inside.get(&parent).map_or(&[], Vec::as_slice)
    }

    /// All categories. Each comes directly before those inside it.
    pub(crate) fn in_order(&self) -> Vec<Shown<'_>> {
        let mut list = Vec::with_capacity(self.nodes.len());
        let next = |parent, level, shown: bool| {
            let ids = self.inside(parent).iter().rev();
            ids.map(move |id| (*id, level, shown))
        };
        let mut open: Vec<_> = next(None, 1, true).collect();
        while let Some((id, level, above)) = open.pop() {
            let node = &self.nodes[&id];
            let shown = above && node.visible;
            list.push(Shown { node, level, shown });
            open.extend(next(Some(id), level + 1, shown));
        }
        list
    }

    /// The category and all above it, from the bottom to the top. It ends after one level too many, so
    /// that a loop in a damaged database cannot keep the program busy for ever.
    fn path(&self, id: Option<i64>) -> impl Iterator<Item = &Node> {
        let node = |id: Option<i64>| id.and_then(|id| self.nodes.get(&id));
        std::iter::successors(node(id), move |below| node(below.parent)).take(MOST_LEVELS + 1)
    }

    /// How many levels a category has, with itself.
    fn height(&self, id: i64) -> usize {
        let (mut height, mut level) = (0, vec![id]);
        while !level.is_empty() && height <= MOST_LEVELS {
            height += 1;
            let next = level.iter().flat_map(|id| self.inside(Some(*id)));
            level = next.copied().collect();
        }
        height
    }

    /// Can `id` go inside `parent`? `None` as `id` is a new category.
    pub(crate) fn check_parent(&self, id: Option<i64>, parent: Option<i64>, found: &mut Found) {
        if parent.is_some_and(|parent| !self.nodes.contains_key(&parent)) {
            found.add("parent", "unknown", "This category does not exist");
        } else if id.is_some() && self.path(parent).any(|above| Some(above.id) == id) {
            let message = "A category cannot be inside itself";
            found.add("parent", "invalid", message);
        } else {
            let height = id.map_or(1, |id| self.height(id));
            if self.path(parent).count() + height > MOST_LEVELS {
                let message = "The tree can have at most 10 levels";
                found.add("parent", "too_deep", message);
            }
        }
    }

    /// Does another category with this parent have the name?
    pub(crate) fn has_name(&self, id: Option<i64>, parent: Option<i64>, name: &str) -> bool {
        let name = key(name);
        let mut others = self.inside(parent).iter();
        others.any(|other| Some(*other) != id && key(&self.nodes[other].name) == name)
    }

    /// The place for a category inside `parent`. `None` if it is already there, or if something is wrong.
    pub(crate) fn spot(
        &self,
        id: Option<i64>,
        parent: Option<i64>,
        target: Target,
        found: &mut Found,
    ) -> Option<Spot> {
        let all = self.inside(parent);
        let others: Vec<_> = all.iter().copied().filter(|o| Some(*o) != id).collect();
        let index = match target {
            Target::First => 0,
            Target::Last => others.len(),
            Target::After(after) => {
                let Some(index) = others.iter().position(|other| *other == after) else {
                    let message = "This is not another category with the same parent";
                    found.add("after", "unknown", message);
                    return None;
                };
                index + 1
            }
        };
        if id.is_some() && all.get(index).copied() == id {
            return None;
        }
        let place = |index: Option<usize>| Some(self.nodes[others.get(index?)?].place);
        let neighbours = (place(index.checked_sub(1)), place(Some(index)));
        if let Some(places) = between(neighbours.0, neighbours.1, 1, 1) {
            return Some(Spot {
                place: places[0],
                others: Vec::new(),
            });
        }
        let mut places = (0..).map(|n: i64| n * SPACE);
        let mut before: Vec<_> = others[..index]
            .iter()
            .copied()
            .zip(places.by_ref().take(index))
            .collect();
        let place = places.next()?;
        before.extend(others[index..].iter().copied().zip(places));
        Some(Spot {
            place,
            others: before,
        })
    }

    /// Those of the given categories that still exist, in the order of the tree.
    pub(crate) fn only(&self, ids: &HashSet<i64>) -> Vec<Shown<'_>> {
        let mut list = self.in_order();
        list.retain(|shown| ids.contains(&shown.node.id));
        list
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(id: i64, parent: Option<i64>, place: i64, visible: bool) -> Node {
        Node {
            id,
            version: Version::new(1),
            parent,
            place,
            name: format!("C{id}"),
            visible,
        }
    }

    #[test]
    fn the_order_and_what_shoppers_see() {
        let tree = Tree::new(vec![
            node(1, None, 9, true),
            node(2, None, 3, false),
            node(3, Some(1), 2, true),
            node(4, Some(1), 1, false),
            node(5, Some(4), 1, true),
            node(6, Some(2), 1, true),
        ]);
        let list = tree.in_order();
        let list: Vec<_> = list.iter().map(|s| (s.node.id, s.level, s.shown)).collect();
        assert_eq!(
            list,
            [
                (2, 1, false),
                (6, 2, false),
                (1, 1, true),
                (4, 2, false),
                (5, 3, false),
                (3, 2, true),
            ]
        );
    }

    #[test]
    fn a_full_space_gives_the_neighbours_new_places() {
        let list = (1..=4).map(|id| node(id, None, id, true)).collect();
        let tree = Tree::new(list);
        let mut found = Found::default();
        let spot = tree.spot(Some(4), None, Target::After(1), &mut found);
        let others = vec![(1, 0), (2, 2 * SPACE), (3, 3 * SPACE)];
        let place = SPACE;
        assert_eq!(spot, Some(Spot { place, others }));
        for same in [Target::Last, Target::After(3)] {
            assert_eq!(tree.spot(Some(4), None, same, &mut found), None);
        }
        assert_eq!(found.into_problems().iter().count(), 0);
    }
}
