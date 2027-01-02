//! Lists of products for shoppers.

use std::fmt;
use std::str::FromStr;

use catalog::api::{ChannelCode, MainImage, main_images, tags as catalog_tags};
use ecomminux_kernel::api::{Page, PageRequest, SharedRead};
use ecomminux_kernel::command::{CommandError, Problems};
use ecomminux_kernel::money::UnitPrice;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sqlx::{Postgres, QueryBuilder};

use crate::price;
use crate::tags::{self, Part};
use crate::wanted::{Fields, Wanted, add_filter, read_alone};

#[derive(Deserialize, JsonSchema)]
pub(crate) struct ListProducts {
    /// Without it, the channel `default`.
    channel: Option<ChannelCode>,
    /// Without it, the main one.
    language: Option<String>,
    /// The ID of a category. Products of categories inside it count too.
    category: Option<i64>,
    /// Words of the name or the SKU, or how they begin. All of them must fit.
    find: Option<String>,
    /// Such as `material:leather,wood;width:10..20`.
    attributes: Option<String>,
    /// Such as `Size:M,L`.
    options: Option<String>,
    /// Such as `10..20`, in the currency of the market.
    price: Option<String>,
    /// The order of the list.
    sort: Option<Sort>,
}

#[derive(Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum Sort {
    /// As staff have put them in the category.
    Place,
    Name,
    Newest,
    LowestPrice,
    HighestPrice,
}

impl Sort {
    fn is_by_price(self) -> bool {
        matches!(self, Self::LowestPrice | Self::HighestPrice)
    }
}

#[derive(Serialize, JsonSchema)]
pub(crate) struct ListedProduct {
    id: i64,
    name: String,
    image: Option<MainImage>,
    /// The lowest one of its variants, for one piece. `None` if nobody can buy it.
    price: Option<UnitPrice>,
    /// Another variant costs more.
    price_varies: bool,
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
    read: SharedRead<ListProducts>,
    page: PageRequest,
) -> Result<Page<ListedProduct>, CommandError> {
    let (database, input) = (&read.database, &read.input);
    let mut problems = Problems::default();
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
        Sort::LowestPrice | Sort::HighestPrice => page.after()?.map(Start::Price),
    };
    let fields = Fields {
        channel: input.channel.clone().unwrap_or_default(),
        language: input.language.clone(),
        category: input.category,
        words: input.find.clone(),
        attributes: input.attributes.clone(),
        options: input.options.clone(),
        price: input.price.clone(),
    };
    let (wanted, _) = Wanted::read(database, fields, problems).await?;
    let mut parts = Vec::new();
    match sort {
        Sort::Place => parts.push(Part::Places),
        Sort::Name => parts.push(Part::Names),
        Sort::Newest => {}
        Sort::LowestPrice | Sort::HighestPrice => parts.push(Part::Prices),
    }
    for tag in wanted.tags(&parts) {
        read.depends_on(tag);
    }
    if wanted.finds_nothing() {
        return Ok(Page::new(Vec::new(), &page, |_| 0));
    }
    let mut query = query(&wanted, sort, after, page.one_more());
    let mut db = database.read().begin().await?;
    read_alone(&mut db).await?;
    let rows: Vec<Row> = query
        .build_query_as()
        // PostgreSQL plans each request for its own values. A shared plan would be slow for most.
        .persistent(false)
        .fetch_all(&mut *db)
        .await?;
    let ids: Vec<_> = rows.iter().map(|row| row.product_id).collect();
    // In the same transaction, so that it is the same moment.
    let prices = price::of_page(&mut db, &wanted, &ids).await?;
    if let Some(time) = price::next_change(&mut db, &wanted).await? {
        read.good_for(time);
    }
    db.commit().await?;
    let rows = Page::new(rows, &page, |row| After {
        id: row.product_id,
        value: row.sorted_by.clone(),
    });
    let ids: Vec<_> = rows.items.iter().map(|row| row.product_id).collect();
    for id in &ids {
        read.depends_on(tags::product(*id));
        read.depends_on(catalog_tags::images(*id));
    }
    let mut images = main_images(database, &ids, &wanted.channel).await?;
    let product = |row: Row| {
        let price = prices.get(&row.product_id);
        ListedProduct {
            id: row.product_id,
            name: row.name,
            image: images.remove(&row.product_id),
            price: price
                .map(|(micros, _)| UnitPrice::from_micros(*micros, wanted.channel.currency)),
            price_varies: price.is_some_and(|(_, varies)| *varies),
        }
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
    Price(After<i64>),
}

fn query(wanted: &Wanted, sort: Sort, after: Option<Start>, limit: i64) -> QueryBuilder<Postgres> {
    let mut sql = QueryBuilder::new("SELECT p.product_id, p.name, ");
    sql.push(match sort {
        Sort::Place => "c.place::text",
        Sort::Name => "p.sort_name",
        Sort::Newest => "NULL",
        Sort::LowestPrice | Sort::HighestPrice => "s.micros::text",
    });
    sql.push(" AS sorted_by");
    let has_price = sort.is_by_price() || wanted.filters.has_price();
    wanted.add_products(&mut sql, has_price);
    wanted.add_price_limits(&mut sql);
    for filter in &wanted.filters.for_product {
        sql.push(" AND ");
        add_filter(&mut sql, "p", filter);
    }
    wanted.add_variant_filters(&mut sql);
    if let Some(after) = after {
        add_after(&mut sql, after, sort);
    }
    sql.push(match sort {
        // Products without a place come last.
        Sort::Place => " ORDER BY c.place, p.product_id",
        Sort::Name => " ORDER BY p.sort_name, p.product_id",
        Sort::Newest => " ORDER BY p.product_id DESC",
        // As in the indexes of PostgreSQL. Products without a price come last in both.
        Sort::LowestPrice => " ORDER BY s.micros, s.product_id",
        Sort::HighestPrice => " ORDER BY s.micros DESC NULLS LAST, s.product_id",
    });
    sql.push(" LIMIT ").push_bind(limit);
    sql
}

/// Only what comes after this product in the list.
fn add_after(sql: &mut QueryBuilder<Postgres>, after: Start, sort: Sort) {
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
        Start::Price(After { id, value }) => match value {
            Some(micros) => {
                let is_after = match sort {
                    Sort::HighestPrice => " AND (s.micros < ",
                    _ => " AND (s.micros > ",
                };
                sql.push(is_after)
                    .push_bind(micros)
                    .push(" OR s.micros = ")
                    .push_bind(micros)
                    .push(" AND s.product_id > ")
                    .push_bind(id)
                    .push(" OR s.micros IS NULL)");
            }
            None => {
                sql.push(" AND s.micros IS NULL AND s.product_id > ")
                    .push_bind(id);
            }
        },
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
