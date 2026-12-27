use std::collections::{HashMap, HashSet};

use ecomminux_kernel::command::{CommandError, Version};
use sqlx::postgres::{PgConnection, PgExecutor};

use super::place::{SPACE, between};
use super::{Node, Target, Tree};

/// Waits until nobody else changes the tree, and keeps them out. Load the tree only after it, so that
/// two moves cannot make a loop together. Changes of the products in a category do not wait.
pub(crate) async fn lock_tree(db: &mut PgConnection) -> Result<(), CommandError> {
    sqlx::raw_sql("LOCK TABLE catalog.category IN SHARE ROW EXCLUSIVE MODE")
        .execute(db)
        .await?;
    Ok(())
}

pub(crate) async fn check_exists(db: impl PgExecutor<'_>, id: i64) -> Result<(), CommandError> {
    let sql = "SELECT EXISTS (SELECT FROM catalog.category WHERE id = $1)";
    let exists: bool = sqlx::query_scalar(sql).bind(id).fetch_one(db).await?;
    if exists {
        Ok(())
    } else {
        Err(CommandError::NotFound("category"))
    }
}

pub(crate) async fn load(db: impl PgExecutor<'_>) -> Result<Tree, CommandError> {
    Ok(load_with(db, 0).await?.0)
}

/// The tree, and the description of one category. One statement, so that both belong together.
pub(crate) async fn load_with(
    db: impl PgExecutor<'_>,
    id: i64,
) -> Result<(Tree, Option<String>), CommandError> {
    type Row = (i64, Version, Option<i64>, i64, String, bool, Option<String>);
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT id, version, parent_id, place, name, visible, CASE WHEN id = $1 THEN description END
         FROM catalog.category",
    )
    .bind(id)
    .fetch_all(db)
    .await?;
    let mut found = None;
    let node = |(id, version, parent, place, name, visible, description)| {
        found = found.take().or(description);
        Node {
            id,
            version,
            parent,
            place,
            name,
            visible,
        }
    };
    let nodes = rows.into_iter().map(node).collect();
    Ok((Tree::new(nodes), found))
}

/// Ignores the ID and the version of the node.
pub(crate) async fn insert(
    db: &mut PgConnection,
    node: &Node,
    description: &str,
) -> Result<i64, CommandError> {
    let id = sqlx::query_scalar(
        "INSERT INTO catalog.category (parent_id, place, name, description, visible)
         VALUES ($1, $2, $3, $4, $5) RETURNING id",
    )
    .bind(node.parent)
    .bind(node.place)
    .bind(&node.name)
    .bind(description)
    .bind(node.visible)
    .fetch_one(db)
    .await?;
    Ok(id)
}

pub(crate) async fn update(
    db: &mut PgConnection,
    node: &Node,
    description: &str,
) -> Result<(), CommandError> {
    sqlx::query(
        "UPDATE catalog.category SET name = $2, description = $3, visible = $4, version = $5
         WHERE id = $1",
    )
    .bind(node.id)
    .bind(&node.name)
    .bind(description)
    .bind(node.visible)
    .bind(node.version)
    .execute(db)
    .await?;
    Ok(())
}

pub(crate) async fn set_parent(
    db: &mut PgConnection,
    id: i64,
    parent: Option<i64>,
) -> Result<(), CommandError> {
    sqlx::query("UPDATE catalog.category SET parent_id = $2 WHERE id = $1")
        .bind(id)
        .bind(parent)
        .execute(db)
        .await?;
    Ok(())
}

/// Each with its new place.
pub(crate) async fn set_places(
    db: &mut PgConnection,
    places: &[(i64, i64)],
) -> Result<(), CommandError> {
    let (ids, places): (Vec<_>, Vec<_>) = places.iter().copied().unzip();
    sqlx::query(
        "UPDATE catalog.category c SET place = n.place
         FROM unnest($1::bigint[], $2::bigint[]) AS n (id, place) WHERE c.id = n.id",
    )
    .bind(ids)
    .bind(places)
    .execute(db)
    .await?;
    Ok(())
}

pub(crate) async fn delete(db: &mut PgConnection, id: i64) -> Result<(), CommandError> {
    sqlx::query("DELETE FROM catalog.category WHERE id = $1")
        .bind(id)
        .execute(db)
        .await?;
    Ok(())
}

/// Waits until nobody else changes the products of this category, its translations, or the category
/// itself.
pub(crate) async fn lock_products(db: &mut PgConnection, id: i64) -> Result<(), CommandError> {
    let sql = "SELECT id FROM catalog.category WHERE id = $1 FOR UPDATE";
    let found: Option<i64> = sqlx::query_scalar(sql).bind(id).fetch_optional(db).await?;
    found.map(|_| ()).ok_or(CommandError::NotFound("category"))
}

/// Those of the products that exist, and whether they are in the category.
pub(crate) async fn known(
    db: &mut PgConnection,
    category: i64,
    products: &[i64],
) -> Result<Vec<(i64, bool)>, CommandError> {
    let list = sqlx::query_as(
        "SELECT p.id, c.product_id IS NOT NULL FROM catalog.product p
         LEFT JOIN catalog.category_product c ON c.product_id = p.id AND c.category_id = $1
         WHERE p.id = ANY($2)",
    )
    .bind(category)
    .bind(products)
    .fetch_all(db)
    .await?;
    Ok(list)
}

pub(crate) async fn remove_products(
    db: &mut PgConnection,
    category: i64,
    products: &[i64],
) -> Result<(), CommandError> {
    sqlx::query(
        "DELETE FROM catalog.category_product WHERE category_id = $1 AND product_id = ANY($2)",
    )
    .bind(category)
    .bind(products)
    .execute(db)
    .await?;
    Ok(())
}

/// Adds products that are not in the category, in this order. Did others get a new place?
pub(crate) async fn add_products(
    db: &mut PgConnection,
    category: i64,
    products: &[i64],
    target: Target,
) -> Result<bool, CommandError> {
    let (before, after) = neighbours(db, category, target).await?;
    let (places, have_others_moved) = match between(before, after, products.len(), 1) {
        Some(places) => (places, false),
        None => (make_room(db, category, before, products.len()).await?, true),
    };
    sqlx::query(
        "INSERT INTO catalog.category_product (category_id, product_id, place)
         SELECT $1, * FROM unnest($2::bigint[], $3::bigint[])",
    )
    .bind(category)
    .bind(products)
    .bind(places)
    .execute(db)
    .await?;
    Ok(have_others_moved)
}

/// The places before and after the target.
async fn neighbours(
    db: &mut PgConnection,
    category: i64,
    target: Target,
) -> Result<(Option<i64>, Option<i64>), CommandError> {
    let sql = match target {
        Target::First => {
            "SELECT NULL::bigint, min(place) FROM catalog.category_product
             WHERE category_id = $1 AND $2 = 0"
        }
        Target::Last => {
            "SELECT max(place), NULL::bigint FROM catalog.category_product
             WHERE category_id = $1 AND $2 = 0"
        }
        Target::After(_) => {
            "SELECT c.place, (SELECT min(place) FROM catalog.category_product n
                 WHERE n.category_id = $1 AND n.place > c.place)
             FROM catalog.category_product c WHERE c.category_id = $1 AND c.product_id = $2"
        }
    };
    let product = match target {
        Target::After(product) => product,
        Target::First | Target::Last => 0,
    };
    let places = sqlx::query_as(sql).bind(category).bind(product);
    Ok(places.fetch_one(db).await?)
}

/// Spreads out the products after `before`, and gives `count` free places directly after it.
async fn make_room(
    db: &mut PgConnection,
    category: i64,
    before: Option<i64>,
    count: usize,
) -> Result<Vec<i64>, CommandError> {
    let mut size = 1000;
    loop {
        // One more than needed, to know where the others end.
        let mut next: Vec<(i64, i64)> = sqlx::query_as(
            "SELECT product_id, place FROM catalog.category_product
             WHERE category_id = $1 AND ($2::bigint IS NULL OR place > $2)
             ORDER BY place LIMIT $3 + 1",
        )
        .bind(category)
        .bind(before)
        .bind(size)
        .fetch_all(&mut *db)
        .await?;
        let is_end = i64::try_from(next.len()).is_ok_and(|found| found <= size);
        let end = if is_end { None } else { next.pop() };
        let end = end.map(|(_, place)| place);
        // Not too close, or there would be no room again soon.
        let places = between(before, end, count + next.len(), SPACE >> 20);
        if let Some(mut places) = places {
            let others = places.split_off(count);
            let ids = next.into_iter().map(|(id, _)| id).collect();
            set_product_places(db, category, ids, others).await?;
            return Ok(places);
        }
        if is_end {
            break;
        }
        size *= 2;
    }
    // The list has reached the largest or smallest number, so all of them get new places.
    let all: Vec<(i64, i64)> = sqlx::query_as(
        "SELECT product_id, place FROM catalog.category_product WHERE category_id = $1
         ORDER BY place",
    )
    .bind(category)
    .fetch_all(&mut *db)
    .await?;
    let start = all.partition_point(|(_, place)| before.is_some_and(|before| *place <= before));
    let places = between(None, None, all.len() + count, 1);
    let mut places = places.ok_or_else(|| CommandError::internal("a category is too large"))?;
    let free = places.drain(start..start + count).collect();
    let ids = all.into_iter().map(|(id, _)| id).collect();
    set_product_places(db, category, ids, places).await?;
    Ok(free)
}

async fn set_product_places(
    db: &mut PgConnection,
    category: i64,
    products: Vec<i64>,
    places: Vec<i64>,
) -> Result<(), CommandError> {
    sqlx::query(
        "UPDATE catalog.category_product c SET place = n.place
         FROM unnest($2::bigint[], $3::bigint[]) AS n (product, place)
         WHERE c.category_id = $1 AND c.product_id = n.product",
    )
    .bind(category)
    .bind(products)
    .bind(places)
    .execute(db)
    .await?;
    Ok(())
}

/// Every category that each product is in, also those above it. A product without one is left out.
pub async fn categories_of_products(
    db: impl PgExecutor<'_>,
    products: &[i64],
) -> Result<HashMap<i64, HashSet<i64>>, CommandError> {
    let sql = "WITH RECURSIVE found (product_id, category_id) AS (
             SELECT product_id, category_id FROM catalog.category_product
             WHERE product_id = ANY($1)
             UNION
             SELECT f.product_id, c.parent_id FROM found f
             JOIN catalog.category c ON c.id = f.category_id WHERE c.parent_id IS NOT NULL)
         SELECT product_id, category_id FROM found";
    let rows: Vec<(i64, i64)> = sqlx::query_as(sql).bind(products).fetch_all(db).await?;
    let mut found: HashMap<_, HashSet<_>> = HashMap::new();
    for (product, category) in rows {
        found.entry(product).or_default().insert(category);
    }
    Ok(found)
}

/// Those of these IDs that are categories.
pub async fn known_categories(
    db: impl PgExecutor<'_>,
    ids: &[i64],
) -> Result<HashSet<i64>, CommandError> {
    let sql = "SELECT id FROM catalog.category WHERE id = ANY($1)";
    let ids: Vec<i64> = sqlx::query_scalar(sql).bind(ids).fetch_all(db).await?;
    Ok(ids.into_iter().collect())
}

/// Those of these IDs that are products, in any state.
pub async fn known_products(
    db: impl PgExecutor<'_>,
    ids: &[i64],
) -> Result<HashSet<i64>, CommandError> {
    let sql = "SELECT id FROM catalog.product WHERE id = ANY($1)";
    let ids: Vec<i64> = sqlx::query_scalar(sql).bind(ids).fetch_all(db).await?;
    Ok(ids.into_iter().collect())
}
