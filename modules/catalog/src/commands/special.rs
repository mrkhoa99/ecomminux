use std::collections::BTreeMap;

use ecomminux_kernel::access::Access;
use ecomminux_kernel::command::{Command, CommandError, Tx, Version};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{PRODUCT, type_of};
use crate::api::{BEFORE_SAVE_SPECIAL_VALUES, EDIT};
use crate::attribute::{self as attributes, AttributeKind, AttributeOwner, AttributeValues};
use crate::language;
use crate::market::{ChannelCode, store as markets};
use crate::product::{Found, State, check_description, check_name};
use crate::special::SpecialValues;
use crate::special::store::{self as special, Place};
use crate::store;

/// Saves what is different for a product in one place and language. Changes only what is given. The
/// product itself does not change, so staff can edit it at the same time.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct SetSpecialValues {
    /// The product.
    pub id: i64,
    /// At most one of this and `channel`. Without both, the values count everywhere.
    pub market: Option<i64>,
    pub channel: Option<ChannelCode>,
    /// The code of a language. Without it, the main one.
    pub language: Option<String>,
    /// The version that the caller read, or `None` if there were no values for this place and language.
    pub version: Option<Version>,
    /// An empty text takes it back, as for the description.
    pub name: Option<String>,
    pub description: Option<String>,
    /// Values by the code of their attribute. `None` takes one back.
    pub attributes: Option<BTreeMap<String, Option<Value>>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SavedSpecialValues {
    /// The product.
    pub id: i64,
    /// Send it with the next change in this place and language. `None` if no values are left.
    pub version: Option<Version>,
}

impl SetSpecialValues {
    /// Notes everything that is wrong with the place. Gives it with the code of the language.
    async fn place(
        &self,
        tx: &mut Tx,
        found: &mut Found,
    ) -> Result<(Place, Option<String>), CommandError> {
        if self.market.is_some() && self.channel.is_some() {
            found.add("market", "invalid", "Send only a market or a channel");
        }
        let mut exist = Vec::new();
        if let Some(id) = self.market {
            exist.push(("market", markets::market(tx.db(), id).await.map(|_| ())));
        }
        let mut channel = None;
        if let Some(code) = &self.channel {
            let known = markets::channel(tx.db(), code).await;
            exist.push(("channel", known.map(|known| channel = Some(known.id))));
        }
        for (field, exists) in exist {
            match exists {
                Err(CommandError::NotFound(_)) => {
                    found.add(field, "unknown", "This does not exist");
                }
                exists => exists?,
            }
        }
        let languages = language::store::all(tx.db()).await?;
        let code = self.language.as_deref();
        let language = languages.other_than_main(code, "language", found);
        let is_known = code.is_none() || languages.is_main(code) || language.is_some();
        if self.market.is_none() && self.channel.is_none() && language.is_none() && is_known {
            let message = "Send a market, a channel or another language. For the normal values, edit the product";
            found.add("language", "required", message);
        }
        let place = Place {
            market: self.market,
            channel,
            language: language.map(|language| language.id),
        };
        Ok((place, language.map(|language| language.code.clone())))
    }

    /// Makes the changes and notes everything that is wrong.
    async fn apply(
        &self,
        tx: &mut Tx,
        product_type: Option<i64>,
        values: &mut SpecialValues,
        found: &mut Found,
    ) -> Result<(), CommandError> {
        if let Some(name) = &self.name {
            let is_empty = name.trim().is_empty();
            values.name = (!is_empty).then(|| check_name(name, found));
        }
        if let Some(description) = &self.description {
            let text = check_description(description, found);
            values.description = Some(text).filter(|text| !text.is_empty());
        }
        let Some(mut changes) = self.attributes.clone().filter(|all| !all.is_empty()) else {
            return Ok(());
        };
        let codes: Vec<_> = changes.keys().map(String::as_str).collect();
        let known = attributes::store::named(tx.db(), &codes).await?;
        if values.language.is_some() {
            changes.retain(|code, _| {
                let has_language = known.get(code).is_none_or(|attribute| {
                    attribute.kind == AttributeKind::Text
                        || attribute.archived
                        || attribute.owner == AttributeOwner::Variant
                });
                if !has_language {
                    let message = "Only texts can differ by language";
                    found.add(format!("attributes.{code}"), "invalid", message);
                }
                has_language
            });
        }
        let product_type = type_of(tx, product_type).await?;
        attributes::set_values(
            &mut values.attributes,
            &Some(changes),
            AttributeOwner::Product,
            &known,
            product_type.as_ref(),
            "",
            found,
        );
        Ok(())
    }
}

impl Command for SetSpecialValues {
    const NAME: &'static str = "catalog.set_special_values";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = SavedSpecialValues;

    async fn run(&self, tx: &mut Tx) -> Result<SavedSpecialValues, CommandError> {
        // The same order as in an edit of a product, so that callers cannot wait in a circle.
        store::lock(tx.db(), self.id).await?;
        if self.attributes.as_ref().is_some_and(|all| !all.is_empty()) {
            attributes::store::keep(tx.db()).await?;
        }
        if self.language.is_some() {
            language::store::keep(tx.db()).await?;
        }
        let (state, product_type) = store::state_and_type(tx.db(), self.id).await?;
        if state == State::Archived.as_str() {
            let message = "an archived product cannot be edited, so restore it first";
            return Err(CommandError::Conflict(message));
        }
        let mut found = Found::default();
        let (place, language) = self.place(tx, &mut found).await?;
        let before = special::load(tx.db(), self.id, place).await?;
        let is_place = !found.has_problems();
        let version = before.as_ref().map(|before| before.version);
        // With a wrong place, there is nothing to compare.
        if is_place && self.version != version {
            return Err(CommandError::Conflict("the record has changed"));
        }
        let old = before.as_ref().map(|before| before.values.clone());
        let old = old.unwrap_or_else(|| SpecialValues {
            product: self.id,
            market: self.market,
            channel: place.channel,
            language,
            name: None,
            description: None,
            attributes: AttributeValues::new(),
        });
        let mut new = old.clone();
        self.apply(tx, product_type, &mut new, &mut found).await?;
        found.into_problems().into_result()?;
        let id = self.id;
        if new == old {
            tx.nothing_to_record();
            return Ok(SavedSpecialValues { id, version });
        }
        let version = match &before {
            Some(before) => special::update(tx.db(), before, &new).await?,
            None => Some(special::insert(tx.db(), &new, place).await?),
        };
        BEFORE_SAVE_SPECIAL_VALUES.run(tx, &new).await?;
        tx.record(PRODUCT, id, "values_changed");
        Ok(SavedSpecialValues { id, version })
    }
}
