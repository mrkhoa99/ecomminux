//! The filters that make sense for a list, and how many products each value has.

use std::collections::{BTreeMap, HashMap};

use catalog::api::{
    AttributeKind, ChannelCode, FilterAttribute, PublicAttribute, filter_attributes, option_names,
    tags as catalog_tags,
};
use ecomminux_kernel::api::SharedRead;
use ecomminux_kernel::command::{CommandError, Database, Problems};
use ecomminux_kernel::money::{Currency, UnitPrice};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sqlx::{Postgres, QueryBuilder};

use crate::filter::{BETWEEN, Filter, PRICE, of_option};
use crate::price;
use crate::tags::Part;
use crate::wanted::{Fields, Wanted, add_filter, read_alone};

/// The same as [`PRICE`] for the highest prices of products.
const HIGHEST: &str = "h";

const MOST_OPTIONS: usize = 50;
/// For each option. The query reads one more.
const MOST_VALUES: usize = 100;

/// The fields of a list, see `list.rs`.
#[derive(Deserialize, JsonSchema)]
pub(crate) struct ReadFilters {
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
}

#[derive(Default, Serialize, JsonSchema)]
pub(crate) struct FiltersOfList {
    products: u32,
    /// `None` if no product has a price.
    price: Option<CountedPrice>,
    attributes: Vec<CountedAttribute>,
    options: Vec<CountedOption>,
}

#[derive(Serialize, JsonSchema)]
struct CountedPrice {
    products: u32,
    from: UnitPrice,
    to: UnitPrice,
}

impl CountedPrice {
    fn read(
        products: u32,
        (low, high): (&Option<String>, &Option<String>),
        currency: Currency,
    ) -> Option<Self> {
        let end = |text: &Option<String>| {
            let micros = text.as_ref()?.parse().ok()?;
            Some(UnitPrice::from_micros(micros, currency))
        };
        Some(Self {
            products,
            from: end(low)?,
            to: end(high)?,
        })
    }
}

#[derive(Serialize, JsonSchema)]
struct CountedAttribute {
    code: String,
    name: String,
    kind: AttributeKind,
    unit: Option<String>,
    #[serde(flatten)]
    counted: Counted,
}

#[derive(Serialize, JsonSchema)]
#[serde(untagged)]
enum Counted {
    Values {
        values: Vec<CountedValue>,
    },
    Range {
        products: u32,
        from: String,
        to: String,
    },
}

#[derive(Serialize, JsonSchema)]
struct CountedOption {
    option: String,
    name: String,
    values: Vec<CountedValue>,
    /// Are there other values, which are not as common?
    more: bool,
}

#[derive(Serialize, JsonSchema)]
struct CountedValue {
    /// For a filter. In the main language.
    value: String,
    /// `None` for yes or no.
    name: Option<String>,
    products: u32,
}

#[derive(sqlx::FromRow)]
struct Row {
    /// Such as in the lists of the index. Without a value for numbers and dates, and empty for the number
    /// of all products.
    text: String,
    products: i64,
    /// One of the products, for options.
    example: Option<i64>,
    low: Option<String>,
    high: Option<String>,
}

impl Row {
    fn products(&self) -> u32 {
        u32::try_from(self.products).unwrap_or(u32::MAX)
    }
}

pub(crate) async fn filters_of_list(
    read: SharedRead<ReadFilters>,
) -> Result<FiltersOfList, CommandError> {
    let (database, input) = (&read.database, &read.input);
    let fields = Fields {
        channel: input.channel.clone().unwrap_or_default(),
        language: input.language.clone(),
        category: input.category,
        words: input.find.clone(),
        attributes: input.attributes.clone(),
        options: input.options.clone(),
        price: input.price.clone(),
    };
    let (wanted, known) = Wanted::read(database, fields, Problems::default()).await?;
    for tag in wanted.tags(&[Part::Filters, Part::Prices]) {
        read.depends_on(tag);
    }
    read.depends_on(catalog_tags::ATTRIBUTES);
    read.depends_on(catalog_tags::WORDS);
    if wanted.finds_nothing() {
        return Ok(FiltersOfList::default());
    }
    let mut query = query(&wanted, &known);
    let mut db = database.read().begin().await?;
    read_alone(&mut db).await?;
    // PostgreSQL expects far too few values, and would sort them on the disk to count them.
    sqlx::query("SET LOCAL enable_sort = off")
        .execute(&mut *db)
        .await?;
    let rows: Vec<Row> = query
        .build_query_as()
        // PostgreSQL plans each request for its own values, as in a list.
        .persistent(false)
        .fetch_all(&mut *db)
        .await?;
    if let Some(time) = price::next_change(&mut db, &wanted).await? {
        read.good_for(time);
    }
    db.commit().await?;

    let mut answer = FiltersOfList::default();
    let mut of_attributes: HashMap<&str, HashMap<&str, &Row>> = HashMap::new();
    let mut of_options: Vec<(&str, Vec<&Row>)> = Vec::new();
    let (mut price, mut highest) = (None, None);
    for row in &rows {
        let Some((name, value)) = row.text.split_once(BETWEEN) else {
            answer.products = row.products();
            continue;
        };
        if name == PRICE {
            price = Some(row);
        } else if name == HIGHEST {
            highest = Some(row);
        } else if let Some(code) = name.strip_prefix('a') {
            of_attributes.entry(code).or_default().insert(value, row);
        } else if let Some((_, rows)) = of_options.iter_mut().find(|(own, _)| *own == name) {
            rows.push(row);
        } else if of_options.len() < MOST_OPTIONS {
            of_options.push((name, vec![row]));
        }
    }
    answer.price = price.and_then(|row| {
        let ends = (&row.low, &highest.unwrap_or(row).high);
        CountedPrice::read(row.products(), ends, wanted.channel.currency)
    });
    let codes: Vec<_> = of_attributes.keys().copied().collect();
    for attribute in filter_attributes(database, &codes, &wanted.channel).await? {
        if let Some(rows) = of_attributes.get(attribute.code.as_str()) {
            answer.attributes.extend(count_attribute(attribute, rows));
        }
    }
    answer.options = count_options(database, &wanted, of_options).await?;
    Ok(answer)
}

/// `None` if nothing is left, because staff have just removed a choice.
fn count_attribute(own: FilterAttribute, rows: &HashMap<&str, &Row>) -> Option<CountedAttribute> {
    let counted = |value: String, name: Option<String>| {
        let products = rows.get(value.as_str())?.products();
        Some(CountedValue {
            value,
            name,
            products,
        })
    };
    let values: Vec<_> = match own.kind {
        AttributeKind::Number | AttributeKind::Date | AttributeKind::Text => Vec::new(),
        AttributeKind::YesNo => {
            let both = ["true", "false"].into_iter();
            both.filter_map(|value| counted(value.to_owned(), None))
                .collect()
        }
        AttributeKind::Choice | AttributeKind::Choices => {
            let choices = own.choices.into_iter();
            choices
                .filter_map(|choice| counted(choice.code, Some(choice.name)))
                .collect()
        }
    };
    let counted = if values.is_empty() {
        let row = rows.get("")?;
        Counted::Range {
            products: row.products(),
            from: row.low.clone()?,
            to: row.high.clone()?,
        }
    } else {
        Counted::Values { values }
    };
    Some(CountedAttribute {
        code: own.code,
        name: own.name,
        kind: own.kind,
        unit: own.unit,
        counted,
    })
}

async fn count_options(
    database: &Database,
    wanted: &Wanted,
    found: Vec<(&str, Vec<&Row>)>,
) -> Result<Vec<CountedOption>, CommandError> {
    // The lists have small letters. The products know how staff write it.
    let shown = found
        .iter()
        .flat_map(|(_, rows)| rows.iter().take(MOST_VALUES));
    let mut examples: Vec<_> = shown.filter_map(|row| row.example).collect();
    examples.sort_unstable();
    examples.dedup();
    let sql = "SELECT o.key, o.value FROM search.variant v, jsonb_each_text(v.options) o
               WHERE v.slot = $1 AND v.product_id = ANY ($2) ORDER BY v.product_id, v.id";
    let pairs: Vec<(String, String)> = sqlx::query_as(sql)
        .bind(wanted.slot)
        .bind(examples)
        .fetch_all(database.read())
        .await?;
    let mut written: HashMap<String, (String, String)> = HashMap::new();
    for (name, value) in pairs {
        let text = of_option(&name, &value);
        written.entry(text).or_insert((name, value));
    }

    let mut words = Vec::new();
    for (_, rows) in &found {
        let own = rows.iter().take(MOST_VALUES);
        let own = own.filter_map(|row| written.get(&row.text));
        for (place, (name, value)) in own.enumerate() {
            if place == 0 {
                words.push((name.as_str(), None));
            }
            words.push((name.as_str(), Some(value.as_str())));
        }
    }
    let names = option_names(database, &words, &wanted.channel).await?;
    let names: BTreeMap<_, _> = words.into_iter().zip(names).collect();

    let mut options = Vec::new();
    for (_, rows) in found {
        let own = rows.iter().take(MOST_VALUES);
        let own: Vec<_> = own
            .filter_map(|row| Some((written.get(&row.text)?, row.products())))
            .collect();
        let Some(((option, _), _)) = own.first() else {
            continue;
        };
        let name = |name: &str, value: Option<&str>| names.get(&(name, value)).cloned();
        let value = |((option, value), products): &(&(String, String), u32)| CountedValue {
            value: value.clone(),
            name: name(option, Some(value)),
            products: *products,
        };
        options.push(CountedOption {
            option: option.clone(),
            name: name(option, None).unwrap_or_else(|| option.clone()),
            values: own.iter().map(value).collect(),
            more: rows.len() > MOST_VALUES,
        });
    }
    Ok(options)
}

/// Looks at each product and variant once, and notes which filters it does not fulfil. With none, it counts
/// for everything. With one, it only counts for the values of the same attribute or option.
fn query(wanted: &Wanted, known: &HashMap<String, PublicAttribute>) -> QueryBuilder<Postgres> {
    let codes = |kind: AttributeKind| -> Vec<String> {
        let own = known.iter().filter(|(_, own)| own.kind == kind);
        own.map(|(code, _)| code.clone()).collect()
    };
    let (numbers, dates) = (codes(AttributeKind::Number), codes(AttributeKind::Date));
    let (for_product, for_variant) = (&wanted.filters.for_product, &wanted.filters.for_variant);
    let own: Vec<_> = for_product
        .iter()
        .chain(for_variant)
        .map(Filter::own)
        .collect();

    // With `OFFSET 0`, PostgreSQL finds `failed` only once. Otherwise it would do so at each place that uses
    // it.
    let mut sql = QueryBuilder::new(
        "WITH p AS MATERIALIZED (SELECT * FROM (
             SELECT p.product_id, p.filters, p.attributes, ",
    );
    // Without filters for variants, the lowest and highest price of each product are enough.
    let by_variant = !for_variant.is_empty();
    if !by_variant {
        sql.push("s.micros, s.highest, ");
    }
    add_failed(&mut sql, "p", for_product, 1);
    sql.push(" AS failed");
    wanted.add_products(&mut sql, !by_variant);
    sql.push(
        " OFFSET 0) p WHERE cardinality(failed) < 2) SELECT text, products, example, low, high FROM (
         SELECT f.text, count(*) AS products, NULL::bigint AS example, 0::bigint AS place,
             coalesce(min(f.number)::text, min(f.date)) AS low,
             coalesce(max(f.number)::text, max(f.date)) AS high
         FROM (SELECT * FROM p WHERE true",
    );
    // Once for each product, and not for each of its values.
    wanted.add_variant_filters(&mut sql);
    sql.push(
        " OFFSET 0) p, LATERAL (SELECT '' COLLATE \"C\" AS text, NULL::numeric AS number,
             NULL::text COLLATE \"C\" AS date UNION ALL ",
    );
    add_values(&mut sql, "p", &numbers, &dates);
    if !by_variant {
        for (name, end) in [(PRICE, "p.micros"), (HIGHEST, "p.highest")] {
            sql.push(" UNION ALL SELECT ")
                .push_bind(format!("{name}{BETWEEN}"));
            sql.push("::text, ")
                .push(end)
                .push("::numeric, NULL WHERE ");
            sql.push(end).push(" IS NOT NULL");
        }
    }
    sql.push(") f WHERE (p.failed = '{}' OR starts_with(f.text, (")
        .push_bind(own.clone())
        .push("::text[])[p.failed[1]]))");
    sql.push(
        " GROUP BY f.text
         UNION ALL
         SELECT text, count(*), min(product_id),
             row_number() OVER (PARTITION BY split_part(text, chr(31), 1)
                 ORDER BY count(*) DESC, text),
             coalesce(min(low)::text, min(first)), coalesce(max(high)::text, max(last))
         FROM (
             SELECT p.product_id, f.text, min(f.number) AS low, max(f.number) AS high,
                 min(f.date) AS first, max(f.date) AS last
             FROM p JOIN ",
    )
    .push(wanted.table("variant"))
    .push(" v ON v.product_id = p.product_id AND v.slot = ")
    .push_bind(wanted.slot);
    if by_variant {
        wanted.add_variant_price(&mut sql);
    }
    sql.push(", LATERAL (SELECT p.failed || ");
    let first = i32::try_from(for_product.len()).unwrap_or(i32::MAX) + 1;
    add_failed(&mut sql, "v", for_variant, first);
    sql.push(" AS failed OFFSET 0) a, LATERAL (");
    add_values(&mut sql, "v", &numbers, &dates);
    if by_variant {
        sql.push(" UNION ALL SELECT ")
            .push_bind(format!("{PRICE}{BETWEEN}"))
            .push("::text, r.micros::numeric, NULL WHERE r.micros IS NOT NULL");
    }
    sql.push(") f WHERE cardinality(a.failed) < 2 AND (a.failed = '{}' OR starts_with(f.text, (")
        .push_bind(own)
        .push("::text[])[a.failed[1]]))")
        .push(" GROUP BY p.product_id, f.text) v GROUP BY text) all_of_them")
        // The choices of an attribute are never as many as the values of an option can be.
        .push(" WHERE starts_with(text, 'a') OR place <= ")
        .push_bind(i64::try_from(MOST_VALUES + 1).unwrap_or(i64::MAX))
        .push(" ORDER BY products DESC, text COLLATE \"C\"");
    sql
}

/// The numbers of the filters that a row of this table does not fulfil, from `first`.
fn add_failed(
    sql: &mut QueryBuilder<Postgres>,
    table: &'static str,
    filters: &[Filter],
    first: i32,
) {
    sql.push("array_remove(ARRAY[");
    for (number, filter) in (first..).zip(filters) {
        if number > first {
            sql.push(", ");
        }
        sql.push("CASE WHEN ");
        add_filter(sql, table, filter);
        sql.push(" THEN NULL ELSE ").push_bind(number).push(" END");
    }
    sql.push("]::int[], NULL)");
}

/// The values of one row of this table that can be counted.
fn add_values(
    sql: &mut QueryBuilder<Postgres>,
    table: &'static str,
    numbers: &[String],
    dates: &[String],
) {
    sql.push("SELECT unnest(").push(table);
    sql.push(".filters) AS text, NULL::numeric AS number, NULL::text COLLATE \"C\" AS date");
    if numbers.is_empty() && dates.is_empty() {
        return;
    }
    sql.push(" UNION ALL SELECT 'a' || key || chr(31), CASE WHEN key = ANY (")
        .push_bind(numbers.to_vec())
        .push(") THEN value::numeric END, CASE WHEN key = ANY (")
        .push_bind(dates.to_vec())
        .push(") THEN value END COLLATE \"C\" FROM jsonb_each_text(")
        .push(table)
        .push(".attributes) WHERE key = ANY (")
        .push_bind([numbers, dates].concat())
        .push(")");
}
