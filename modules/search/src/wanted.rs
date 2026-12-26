//! Which products a visitor wants to see. A list and its filters read it in the same way.

use std::collections::HashMap;

use catalog::api::{
    OpenChannel, PublicAttribute, open_channel, public_attributes, tags as catalog_tags,
};
use ecomminux_kernel::command::{CommandError, Database, Problems};
use sqlx::{PgConnection, Postgres, QueryBuilder};

use crate::filter::{Filter, Filters};
use crate::index::Products;
use crate::tags::{self, Part};

const LONGEST_SEARCH: usize = 100;
/// Since this version, the index has words and filters.
const VERSION: i32 = 2;

/// The fields of a request.
pub(crate) struct Fields {
    pub(crate) channel: i64,
    pub(crate) language: Option<String>,
    pub(crate) category: Option<i64>,
    pub(crate) words: Option<String>,
    pub(crate) attributes: Option<String>,
    pub(crate) options: Option<String>,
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
        let channel = open_channel(database, fields.channel, fields.language.as_deref()).await?;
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
        if !(self.filters.for_product.is_empty() && self.filters.for_variant.is_empty()) {
            parts.push(Part::Filters);
            tags.push(catalog_tags::ATTRIBUTES.to_owned());
        }
        let own = parts.iter();
        tags.extend(own.map(|part| tags::part(*part, self.channel.id, self.category)));
        tags
    }

    pub(crate) fn finds_nothing(&self) -> bool {
        matches!(self.words, Words::Nothing)
    }

    /// The products `p` without the filters, and their category `c` if there is one. More conditions can
    /// follow.
    pub(crate) fn add_products(&self, sql: &mut QueryBuilder<Postgres>) {
        sql.push(" FROM search.product p");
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
            .push_bind(self.channel.id)
            .push(" AND p.language = ")
            .push_bind(self.channel.language.clone().unwrap_or_default());
        if let Words::All(words) = &self.words {
            sql.push(" AND p.words @@ ")
                .push_bind(words.clone())
                .push("::text::tsquery");
        }
    }

    /// Only products with one variant that has everything. Nothing if no filter is for variants.
    pub(crate) fn add_variant_filters(&self, sql: &mut QueryBuilder<Postgres>) {
        if self.filters.for_variant.is_empty() {
            return;
        }
        sql.push(
            " AND EXISTS (SELECT FROM search.variant v
                 WHERE v.product_id = p.product_id AND v.slot = ",
        )
        .push_bind(self.slot);
        for filter in &self.filters.for_variant {
            sql.push(" AND ");
            add_filter(sql, "v", filter);
        }
        sql.push(")");
    }
}

/// PostgreSQL would often start more processes for a few products, or compile the query. That takes
/// longer than reading them, and one visitor could keep several processors busy. Until the end of the
/// transaction.
pub(crate) async fn read_alone(db: &mut PgConnection) -> Result<(), CommandError> {
    let sql = "SELECT set_config('max_parallel_workers_per_gather', '0', true),
        set_config('jit', 'off', true)";
    sqlx::query(sql).execute(db).await?;
    Ok(())
}

pub(crate) fn add_filter(sql: &mut QueryBuilder<Postgres>, table: &'static str, filter: &Filter) {
    match filter {
        Filter::OneOf(texts) => {
            sql.push(table)
                .push(".filters && ")
                .push_bind(texts.clone());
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
