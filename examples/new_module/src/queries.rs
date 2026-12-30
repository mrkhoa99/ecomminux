//! What can be read.

use ecomminux_kernel::api::{Page, PageRequest, Read};
use ecomminux_kernel::command::CommandError;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Deserialize, JsonSchema)]
pub(crate) struct ListItems {}

#[derive(Serialize, JsonSchema, sqlx::FromRow)]
pub(crate) struct Item {
    id: i64,
    name: String,
}

/// In the order in which they were added.
pub(crate) async fn list_items(
    read: Read<ListItems>,
    page: PageRequest,
) -> Result<Page<Item>, CommandError> {
    let sql = "SELECT id, name FROM new_module.item
         WHERE id > coalesce($1::bigint, 0) ORDER BY id LIMIT $2";
    let items = sqlx::query_as(sql)
        .bind(page.after::<i64>()?)
        .bind(page.one_more())
        .fetch_all(read.database.read())
        .await?;
    Ok(Page::new(items, &page, |item: &Item| item.id))
}
