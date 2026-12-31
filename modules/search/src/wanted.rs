//! Which products a visitor wants to see. A list and its filters read it in the same way.

use std::collections::HashMap;

use catalog::api::{
    ChannelCode, OpenChannel, PublicAttribute, open_channel, public_attributes,
    tags as catalog_tags,
};
use ecomminux_kernel::command::{CommandError, Database, Problems};
use sqlx::{PgConnection, Postgres, QueryBuilder};

use crate::filter::{Filter, Filters};
use crate::index::Products;
use crate::tags::{self, Part};

const LONGEST_SEARCH: usize = 100;
/// Since this version, the index has prices.
pub(crate) const VERSION: i32 = 3;

/// The fields of a request.
pub(crate) struct Fields {
    pub(crate) channel: ChannelCode,
    pub(crate) language: Option<String>,
    pub(crate) category: Option<i64>,
    pub(crate) words: Option<String>,
    pub(crate) attributes: Option<String>,
    pub(crate) options: Option<String>,
    pub(crate) price: Option<String>,
}

/// A request without mistakes.
pub(crate) struct Wanted {
    pub(crate) slot: i16,
    pub(crate) channel: OpenChannel,
    category: Option<i64>,
    words: Words,
    pub(crate) filters: Filters,
}

enum Words {
    Any,
    /// As a query for PostgreSQL.
    All(String),
    /// Without a letter or digit, so no product has them.
    Nothing,
}

impl Wanted {
    /// `problems` has the mistakes in the other fields. Also gives the attributes that can be filters.
    pub(crate) async fn read(
        database: &Database,
        fields: Fields,
        mut problems: Problems,
    ) -> Result<(Self, HashMap<String, PublicAttribute>), CommandError> {
        let channel = open_channel(database, &fields.channel, fields.language.as_deref()).await?;
        let words = fields.words.as_deref().map(str::trim);
        let words = words.filter(|words| !words.is_empty());
        let length = words.map_or(0, |words| words.chars().count());
        let message = "Enter at most 100 characters";
        problems.check(length <= LONGEST_SEARCH, "words", "too_long", message);
        // Not from the index, because a private one must soon not be a filter any more.
        let known = public_attributes(database.read()).await?;
        let mut filters = Filters::default();
        if let Some(text) = &fields.attributes {
            filters.add_attributes(text, &known, &mut problems);
        }
        if let Some(text) = &fields.options {
            filters.add_options(text, &mut problems);
        }
        if let Some(text) = &fields.price {
            filters.add_price(text, channel.currency, &mut problems);
        }
        problems.into_result()?;

        let slot = database.index_slot_since::<Products>(VERSION).await?;
        let words = match words {
            None => Words::Any,
            Some(words) => {
                // As a value of its own, so that PostgreSQL sees how rare the words are.
                let sql = "SELECT string_agg(quote_literal(word) || ':*', ' & ')
                           FROM unnest((search.words_of($1))[1:10]) AS word";
                let words: Option<String> = sqlx::query_scalar(sql)
                    .bind(words)
                    .fetch_one(database.read())
                    .await?;
                words.map_or(Words::Nothing, Words::All)
            }
        };
        let wanted = Self {
            slot: slot.number(),
            channel,
            category: fields.category,
            words,
            filters,
        };
        Ok((wanted, known))
    }

    /// What the answer depends on, besides the products that it shows. `parts` are those that the answer always
    /// uses.
    pub(crate) fn tags(&self, parts: &[Part]) -> Vec<String> {
        let mut tags = vec![
            tags::INDEX.to_owned(),
            catalog_tags::LANGUAGES.to_owned(),
            catalog_tags::channel(self.channel.id),
        ];
        let mut parts = parts.to_vec();
        parts.push(Part::Products);
        if !matches!(self.words, Words::Any) {
            parts.push(Part::Names);
        }
        if self.filters.has_price() {
            parts.push(Part::Prices);
        }
        if self.filters.has_others() {
            parts.push(Part::Filters);
            tags.push(catalog_tags::ATTRIBUTES.to_owned());
        }
        let own = parts.iter();
        tags.extend(own.map(|part| {
            let place = match part {
                Part::Prices => self.channel.market,
                _ => self.channel.id,
            };
            tags::part(*part, place, self.category)
        }));
        tags
    }

    pub(crate) fn finds_nothing(&self) -> bool {
        matches!(self.words, Words::Nothing)
    }

    /// The half of a table that is read. PostgreSQL has statistics for each half, but not for both together. With
    /// the name of the whole table, it expects far too many rows, and reads everything.
    pub(crate) fn table(&self, name: &str) -> String {
        format!("search.{name}_{}", self.slot)
    }

    /// The products `p` without the filters, and their category `c` if there is one. With `has_price`, also the
    /// price `s` of each, which can be null. More conditions can follow.
    pub(crate) fn add_products(&self, sql: &mut QueryBuilder<Postgres>, has_price: bool) {
        sql.push(" FROM ").push(self.table("product")).push(" p");
        if has_price {
            sql.push(" JOIN ").push(self.table("price"));
            sql.push(" s ON s.product_id = p.product_id");
            self.add_now(sql, "s");
        }
        if let Some(category) = self.category {
            sql.push(" JOIN ").push(self.table("product_category"));
            sql.push(" c ON c.product_id = p.product_id AND c.slot = ")
                .push_bind(self.slot)
                .push(" AND c.category_id = ")
                .push_bind(category);
        }
        sql.push(" WHERE p.slot = ")
            .push_bind(self.slot)
            .push(" AND p.channel_id = ")
            .push_bind(self.channel.id)
            .push(" AND p.language = ")
            .push_bind(self.channel.language.clone().unwrap_or_default());
        if let Words::All(words) = &self.words {
            sql.push(" AND p.words @@ ")
                .push_bind(words.clone())
                .push("::text::tsquery");
        }
    }

    /// Leaves out products `p` whose price `s` shows that no variant fulfils the filter for prices.
    pub(crate) fn add_price_limits(&self, sql: &mut QueryBuilder<Postgres>) {
        for filter in &self.filters.for_variant {
            if let Filter::Price { from, to } = filter {
                sql.push(" AND s.micros IS NOT NULL");
                for (sign, end) in [(" AND s.highest >= ", from), (" AND s.micros <= ", to)] {
                    if let Some(end) = end {
                        sql.push(sign).push_bind(*end);
                    }
                }
            }
        }
    }

    /// Only what this table with prices has for the market at this moment. That is at most one row.
    fn add_now(&self, sql: &mut QueryBuilder<Postgres>, table: &'static str) {
        sql.push(" AND ").push(table).push(".slot = ");
        sql.push_bind(self.slot);
        sql.push(" AND ").push(table).push(".market_id = ");
        sql.push_bind(self.channel.market);
        sql.push(" AND ")
            .push(table)
            .push(".starts_at <= now() AND ");
        sql.push(table).push(".ends_at > now()");
    }

    /// The price `r` of the variant `v`. All its columns are null if there is none.
    pub(crate) fn add_variant_price(&self, sql: &mut QueryBuilder<Postgres>) {
        sql.push(" LEFT JOIN ").push(self.table("variant_price"));
        sql.push(" r ON r.product_id = v.product_id AND r.variant_id = v.id");
        self.add_now(sql, "r");
    }

    /// Only products with one variant that has everything. Nothing if no filter is for variants.
    pub(crate) fn add_variant_filters(&self, sql: &mut QueryBuilder<Postgres>) {
        if self.filters.for_variant.is_empty() {
            return;
        }
        sql.push(" AND EXISTS (SELECT FROM ");
        if self.filters.for_variant.iter().all(Filter::is_price) {
            sql.push(self.table("variant_price"));
            sql.push(" r WHERE r.product_id = p.product_id");
            self.add_now(sql, "r");
        } else {
            sql.push(self.table("variant")).push(" v");
            if self.filters.has_price() {
                self.add_variant_price(sql);
            }
            sql.push(" WHERE v.product_id = p.product_id AND v.slot = ")
                .push_bind(self.slot);
        }
        for filter in &self.filters.for_variant {
            sql.push(" AND ");
            add_filter(sql, "v", filter);
        }
        if self.filters.has_price() {
            // PostgreSQL cannot guess how many variants have both a price and a size. With this, it looks at one product
            // after the other, and stops when a page is full.
            sql.push(" OFFSET 0");
        }
        sql.push(")");
    }
}

/// PostgreSQL would often start more processes for a few products, or compile the query. That takes
/// longer than reading them, and one visitor could keep several processors busy. Until the end of the
/// transaction.
pub(crate) async fn read_alone(db: &mut PgConnection) -> Result<(), CommandError> {
    let sql = "SELECT set_config('max_parallel_workers_per_gather', '0', true),
        set_config('jit', 'off', true),
        set_config('enable_memoize', 'off', true)";
    sqlx::query(sql).execute(db).await?;
    Ok(())
}

/// A filter for prices needs the price `r`.
pub(crate) fn add_filter(sql: &mut QueryBuilder<Postgres>, table: &'static str, filter: &Filter) {
    match filter {
        Filter::OneOf(texts) => {
            sql.push(table)
                .push(".filters && ")
                .push_bind(texts.clone());
        }
        Filter::Price { from, to } => {
            sql.push("(r.micros IS NOT NULL");
            for (sign, end) in [(" AND r.micros >= ", from), (" AND r.micros <= ", to)] {
                if let Some(end) = end {
                    sql.push(sign).push_bind(*end);
                }
            }
            sql.push(")");
        }
        Filter::Within {
            code,
            is_date,
            ranges,
        } => {
            // A date such as 2026-12-25 is compared as the number 20261225.
            let number = |text: &String| match is_date {
                true => text.replace('-', ""),
                false => text.clone(),
            };
            let from: Vec<_> = ranges
                .iter()
                .map(|own| own.from.as_ref().map(number))
                .collect();
            let to: Vec<_> = ranges
                .iter()
                .map(|own| own.to.as_ref().map(number))
                .collect();
            sql.push(if *is_date { "(replace(" } else { "((" });
            sql.push(table)
                .push(".attributes ->> ")
                .push_bind(code.clone());
            sql.push(if *is_date { ", '-', '')" } else { ")" });
            // PostgreSQL makes one value of all ranges, and only once. A visitor can send many.
            sql.push(
                "::numeric <@ (SELECT range_agg(numrange(low, high, '[]'))
                 FROM unnest(",
            )
            .push_bind(from)
            .push("::numeric[], ")
            .push_bind(to)
            .push("::numeric[]) AS r (low, high) WHERE coalesce(low <= high, true)))");
        }
    }
}
