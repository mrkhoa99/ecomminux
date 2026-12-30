use ecomminux_kernel::access::Access;
use ecomminux_kernel::command::{Command, CommandError, Tx, Version};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::api::MANAGE_CATEGORIES;
use crate::category::{Node, Position, Target, store};
use crate::product::Found;

/// The kind of these entries in the change log.
pub(super) const CATEGORY: &str = "catalog.category";

const MOST_CATEGORIES: usize = 5000;
pub(super) const LONGEST_NAME: usize = 200;
const LONGEST_DESCRIPTION: usize = 10_000;

/// The answer of a change of a category.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SavedCategory {
    pub id: i64,
    /// Send it with the next edit.
    pub version: Version,
}

pub(super) fn check_description(description: &str, found: &mut Found) {
    if description.chars().count() > LONGEST_DESCRIPTION {
        let message = "Enter at most 10000 characters";
        found.add("description", "too_long", message);
    }
}

const SAME_NAME: &str = "Another category in the same place has this name";

/// Adds a category. It is hidden, unless the request says something else.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct AddCategory {
    pub name: String,
    pub description: Option<String>,
    pub visible: Option<bool>,
    /// Without it, the category is at the top.
    pub parent: Option<i64>,
    /// Without it and `after`, the category is the last.
    pub position: Option<Position>,
    pub after: Option<i64>,
}

impl Command for AddCategory {
    const NAME: &'static str = "catalog.add_category";
    const ACCESS: Access = Access::Needs(&MANAGE_CATEGORIES);
    type Output = SavedCategory;

    async fn run(&self, tx: &mut Tx) -> Result<SavedCategory, CommandError> {
        store::lock_tree(tx.db()).await?;
        let tree = store::load(tx.db()).await?;
        if tree.len() >= MOST_CATEGORIES {
            let message = "a shop can have at most 5000 categories";
            return Err(CommandError::Conflict(message));
        }
        let mut found = Found::default();
        let name = found.text("name", &self.name, LONGEST_NAME);
        if tree.has_name(None, self.parent, &name) {
            found.add("name", "taken", SAME_NAME);
        }
        let description = self.description.clone().unwrap_or_default();
        check_description(&description, &mut found);
        tree.check_parent(None, self.parent, &mut found);
        let target = Target::read(self.position, self.after, &mut found);
        let target = target.unwrap_or(Target::Last);
        let spot = tree.spot(None, self.parent, target, &mut found);
        found.into_problems().into_result()?;
        let spot = spot.ok_or_else(|| CommandError::internal("a new category has no place"))?;

        store::set_places(tx.db(), &spot.others).await?;
        let version = Version::new(1);
        let node = Node {
            id: 0,
            version,
            parent: self.parent,
            place: spot.place,
            name,
            visible: self.visible.unwrap_or(false),
        };
        let id = store::insert(tx.db(), &node, &description).await?;
        tx.record(CATEGORY, id, "created");
        Ok(SavedCategory { id, version })
    }
}

/// Changes only what is given.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct EditCategory {
    pub id: i64,
    /// The version that the caller read.
    pub version: Version,
    pub name: Option<String>,
    pub description: Option<String>,
    pub visible: Option<bool>,
}

impl Command for EditCategory {
    const NAME: &'static str = "catalog.edit_category";
    const ACCESS: Access = Access::Needs(&MANAGE_CATEGORIES);
    type Output = SavedCategory;

    async fn run(&self, tx: &mut Tx) -> Result<SavedCategory, CommandError> {
        store::lock_tree(tx.db()).await?;
        let id = self.id;
        let (tree, old) = store::load_with(tx.db(), id).await?;
        let (Some(before), Some(old)) = (tree.get(id), old) else {
            return Err(CommandError::NotFound("category"));
        };
        let next = self.version.check(before.version)?;
        let mut after = before.clone();
        let mut found = Found::default();
        if let Some(name) = &self.name {
            after.name = found.text("name", name, LONGEST_NAME);
            if tree.has_name(Some(id), before.parent, &after.name) {
                found.add("name", "taken", SAME_NAME);
            }
        }
        let description = self.description.as_ref().unwrap_or(&old);
        check_description(description, &mut found);
        after.visible = self.visible.unwrap_or(before.visible);
        found.into_problems().into_result()?;
        if after == *before && *description == old {
            tx.nothing_to_record();
            let version = before.version;
            return Ok(SavedCategory { id, version });
        }
        after.version = next;
        store::update(tx.db(), &after, description).await?;
        tx.record(CATEGORY, id, "edited");
        if after.visible != before.visible {
            tx.record(CATEGORY, id, "visibility_changed");
        }
        Ok(SavedCategory { id, version: next })
    }
}

/// Moves a category with everything inside it. It needs no version, because it says where the category
/// goes, and is checked against the newest tree.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct MoveCategory {
    pub id: i64,
    /// Without it, the category moves to the top.
    pub parent: Option<i64>,
    /// Without it and `after`, the category is the last.
    pub position: Option<Position>,
    pub after: Option<i64>,
}

impl Command for MoveCategory {
    const NAME: &'static str = "catalog.move_category";
    const ACCESS: Access = Access::Needs(&MANAGE_CATEGORIES);
    type Output = SavedCategory;

    async fn run(&self, tx: &mut Tx) -> Result<SavedCategory, CommandError> {
        store::lock_tree(tx.db()).await?;
        let tree = store::load(tx.db()).await?;
        let id = self.id;
        let node = tree.get(id).ok_or(CommandError::NotFound("category"))?;
        let mut found = Found::default();
        tree.check_parent(Some(id), self.parent, &mut found);
        if tree.has_name(Some(id), self.parent, &node.name) {
            found.add("parent", "taken", SAME_NAME);
        }
        let target = Target::read(self.position, self.after, &mut found);
        let target = target.unwrap_or(Target::Last);
        let spot = tree.spot(Some(id), self.parent, target, &mut found);
        found.into_problems().into_result()?;
        let version = node.version;
        let Some(mut spot) = spot else {
            tx.nothing_to_record();
            return Ok(SavedCategory { id, version });
        };
        spot.others.push((id, spot.place));
        store::set_places(tx.db(), &spot.others).await?;
        store::set_parent(tx.db(), id, self.parent).await?;
        tx.record(CATEGORY, id, "moved");
        if self.parent != node.parent {
            tx.record(CATEGORY, id, "parent_changed");
        }
        Ok(SavedCategory { id, version })
    }
}

/// Deletes a category that has no others inside it. Its products stay.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct DeleteCategory {
    pub id: i64,
}

/// The answer if there is no version to send next.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ChangedCategory {
    pub id: i64,
}

impl Command for DeleteCategory {
    const NAME: &'static str = "catalog.delete_category";
    const ACCESS: Access = Access::Needs(&MANAGE_CATEGORIES);
    type Output = ChangedCategory;

    async fn run(&self, tx: &mut Tx) -> Result<ChangedCategory, CommandError> {
        store::lock_tree(tx.db()).await?;
        let tree = store::load(tx.db()).await?;
        let id = self.id;
        tree.get(id).ok_or(CommandError::NotFound("category"))?;
        let count = tree.inside(Some(id)).len();
        let mut found = Found::default();
        if count > 0 {
            let message = format!("Categories inside it that must go first: {count}");
            found.add("id", "in_use", &message);
        }
        found.into_problems().into_result()?;
        store::delete(tx.db(), id).await?;
        tx.record(CATEGORY, id, "deleted");
        Ok(ChangedCategory { id })
    }
}
