//! Lists of products for shoppers.

use std::fmt;
use std::str::FromStr;

use catalog::api::{MainImage, main_images, open_channel, public_attributes};
use ecomminux_kernel::api::{Page, PageRequest, Read};
use ecomminux_kernel::command::{CommandError, Problems};
use serde::{Deserialize, Serialize};
use sqlx::{Postgres, QueryBuilder};

use crate::filter::{Filter, Filters, Range};
use crate::index::Products;

const LONGEST_SEARCH: usize = 100;
/// Since this version, the index has words and filters.
const VERSION: i32 = 2;

#[derive(Deserialize)]
pub(crate) struct ListProducts {
    channel: i64,
    /// Without it, the main one.
    language: Option<String>,
    category: Option<i64>,
    words: Option<String>,
    /// Such as `material:leather,wood;width:10..20`.
    attributes: Option<String>,
    /// Such as `Size:M,L`.
    options: Option<String>,
    sort: Option<Sort>,
}

#[derive(Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Sort {
    /// As staff have put them in the category.
    Place,
    Name,
    Newest,
}

#[derive(Serialize)]
pub(crate) struct ListedProduct {
    id: i64,
    name: String,
    image: Option<MainImage>,
}

#[derive(sqlx::FromRow)]
struct Row {
    product_id: i64,
    name: String,
    /// What the list is sorted by, before the ID.
    sorted_by: Option<String>,
}

/// The last product of a page, with `T` for what the list is sorted by. It has this value, because the product may be gone when the next page is read.
struct After<T> {
    id: i64,
    value: Option<T>,
}

impl<T: fmt::Display> fmt::Display for After<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.id)?;
        match &self.value {
            Some(value) => write!(f, " {value}"),
            None => Ok(()),
        }
    }
}

impl<T: FromStr> FromStr for After<T> {
    type Err = ();

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let (id, value) = match text.split_once(' ') {
            Some((id, value)) => (id, Some(value.parse().map_err(|_| ())?)),
            None => (text, None),
        };
        let id = id.parse().map_err(|_| ())?;
        Ok(Self { id, value })
    }
}

pub(crate) async fn list_products(
    read: Read<ListProducts>,
    page: PageRequest,
) -> Result<Page<ListedProduct>, CommandError> {
    let (database, input) = (&read.database, read.input);
    let channel = open_channel(database, input.channel, input.language.as_deref()).await?;
    let mut problems = Problems::default();
    let words = input.words.as_deref().map(str::trim);
    let words = words.filter(|words| !words.is_empty());
    let length = words.map_or(0, |words| words.chars().count());
    let message = "Enter at most 100 characters";
    problems.check(length <= LONGEST_SEARCH, "words", "too_long", message);
    let sort = match (input.sort, input.category) {
        (None, Some(_)) => Sort::Place,
        (None, None) => Sort::Newest,
        (Some(sort), category) => {
            let has_places = sort != Sort::Place || category.is_some();
            let message = "Only the products of a category have places";
            problems.check(has_places, "sort", "invalid", message);
            sort
        }
    };
    // Anybody can write a place, so each part is read before PostgreSQL gets it.
    let after = match sort {
        Sort::Place => page.after()?.map(Start::Place),
        Sort::Name => page.after()?.map(Start::Name),
        Sort::Newest => page.after()?.map(Start::Newest),
    };
    let mut filters = Filters::default();
    if let Some(text) = &input.attributes {
        // Asked every time, because a private one must not be a filter from the moment of the change.
        let known = public_attributes(database.read()).await?;
        filters.add_attributes(text, &known, &mut problems);
    }
    if let Some(text) = &input.options {
        filters.add_options(text, &mut problems);
    }
    problems.into_result()?;

    let slot = database.index_slot_since::<Products>(VERSION).await?;
    let mut words_in_index = None;
    if let Some(words) = words {
        // As a value of its own, so that PostgreSQL sees how rare the words are.
        let sql = "SELECT string_agg(quote_literal(word) || ':*', ' & ')
                   FROM unnest((search.words_of($1))[1:10]) AS word";
        words_in_index = sqlx::query_scalar(sql)
            .bind(words)
            .fetch_one(database.read())
            .await?;
        if words_in_index.is_none() {
            return Ok(Page::new(Vec::new(), &page, |_| 0));
        }
    }
    let list = List {
        slot: slot.number(),
        channel: channel.id,
        language: channel.language.clone().unwrap_or_default(),
        category: input.category,
        words: words_in_index,
        filters,
        sort,
        after,
        limit: page.one_more(),
    };
    let mut query = list.query();
    let mut db = database.read().begin().await?;
    // PostgreSQL would often start more processes for a few products, or compile the query. That takes
    // longer than reading them, and one visitor could keep several processors busy.
    let alone = "SELECT set_config('max_parallel_workers_per_gather', '0', true),
        set_config('jit', 'off', true)";
    sqlx::query(alone).execute(&mut *db).await?;
    let rows: Vec<Row> = query
        .build_query_as()
        // PostgreSQL plans each request for its own values. A shared plan would be slow for most.
        .persistent(false)
        .fetch_all(&mut *db)
        .await?;
    db.commit().await?;
    let rows = Page::new(rows, &page, |row| After {
        id: row.product_id,
        value: row.sorted_by.clone(),
    });
    let ids: Vec<_> = rows.items.iter().map(|row| row.product_id).collect();
    let mut images = main_images(database, &ids, &channel).await?;
    let product = |row: Row| ListedProduct {
        id: row.product_id,
        name: row.name,
        image: images.remove(&row.product_id),
    };
    Ok(Page {
        items: rows.items.into_iter().map(product).collect(),
        next: rows.next,
    })
}

/// Where a page begins, in each order.
enum Start {
    Place(After<i64>),
    Name(After<String>),
    Newest(After<String>),
}

/// A request without mistakes.
struct List {
    slot: i16,
    channel: i64,
    language: String,
    category: Option<i64>,
    /// As a query for PostgreSQL.
    words: Option<String>,
    filters: Filters,
    sort: Sort,
    after: Option<Start>,
    limit: i64,
}

impl List {
    fn query(self) -> QueryBuilder<Postgres> {
        let mut sql = QueryBuilder::new("SELECT p.product_id, p.name, ");
        sql.push(match self.sort {
            Sort::Place => "c.place::text",
            Sort::Name => "p.sort_name",
            Sort::Newest => "NULL",
        });
        sql.push(" AS sorted_by FROM search.product p");
        if let Some(category) = self.category {
            sql.push(
                " JOIN search.product_category c ON c.product_id = p.product_id AND c.slot = ",
            )
            .push_bind(self.slot)
            .push(" AND c.category_id = ")
            .push_bind(category);
        }
        sql.push(" WHERE p.slot = ")
            .push_bind(self.slot)
            .push(" AND p.channel_id = ")
            .push_bind(self.channel)
            .push(" AND p.language = ")
            .push_bind(self.language);
        if let Some(words) = self.words {
            sql.push(" AND p.words @@ ")
                .push_bind(words)
                .push("::text::tsquery");
        }
        for filter in self.filters.for_product {
            sql.push(" AND ");
            add_filter(&mut sql, "p", filter);
        }
        if !self.filters.for_variant.is_empty() {
            sql.push(
                " AND EXISTS (SELECT FROM search.variant v
                     WHERE v.product_id = p.product_id AND v.slot = ",
            )
            .push_bind(self.slot);
            for filter in self.filters.for_variant {
                sql.push(" AND ");
                add_filter(&mut sql, "v", filter);
            }
            sql.push(")");
        }
        if let Some(after) = self.after {
            add_after(&mut sql, after);
        }
        sql.push(match self.sort {
            // Products without a place come last.
            Sort::Place => " ORDER BY c.place, p.product_id",
            Sort::Name => " ORDER BY p.sort_name, p.product_id",
            Sort::Newest => " ORDER BY p.product_id DESC",
        });
        sql.push(" LIMIT ").push_bind(self.limit);
        sql
    }
}

/// Only what comes after this product in the list.
fn add_after(sql: &mut QueryBuilder<Postgres>, after: Start) {
    match after {
        Start::Newest(After { id, .. }) => {
            sql.push(" AND p.product_id < ").push_bind(id);
        }
        Start::Name(After { id, value }) => {
            sql.push(" AND (p.sort_name, p.product_id) > (")
                .push_bind(value.unwrap_or_default())
                .push(", ")
                .push_bind(id)
                .push(")");
        }
        Start::Place(After { id, value }) => match value {
            Some(place) => {
                sql.push(" AND ((c.place, p.product_id) > (")
                    .push_bind(place)
                    .push(", ")
                    .push_bind(id)
                    .push(") OR c.place IS NULL)");
            }
            None => {
                sql.push(" AND c.place IS NULL AND p.product_id > ")
                    .push_bind(id);
            }
        },
    }
}

fn add_filter(sql: &mut QueryBuilder<Postgres>, table: &'static str, filter: Filter) {
    match filter {
        Filter::OneOf(texts) => {
            sql.push(table).push(".filters && ").push_bind(texts);
        }
        Filter::Within {
            code,
            is_date,
            ranges,
        } => {
            // A date is text in the form 2026-12-25, so its order is that of the text.
            let kind = if is_date {
                "::text COLLATE \"C\""
            } else {
                "::numeric"
            };
            sql.push("(false");
            for Range { from, to } in ranges {
                sql.push(" OR (").push(table).push(".attributes ? ");
                sql.push_bind(code.clone());
                for (end, compare) in [(from, " >= "), (to, " <= ")] {
                    let Some(end) = end else { continue };
                    sql.push(" AND (").push(table).push(".attributes ->> ");
                    sql.push_bind(code.clone()).push(")").push(kind);
                    sql.push(compare).push_bind(end).push(kind);
                }
                sql.push(")");
            }
            sql.push(")");
        }
    }
}
