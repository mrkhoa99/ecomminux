use std::fmt;

use ecomminux_kernel::command::{CommandError, Database, Tx};
use ecomminux_kernel::hook::Hooks;
use sqlx::PgExecutor;

use crate::api::PlaceOf;
use crate::declare::{All, Declared, Form, Secret, Setting};

/// The value from the environment. An empty one is the same as none.
pub(crate) fn from_environment(one: &Declared) -> Option<String> {
    let Form::Secret(variable) = one.form else {
        return None;
    };
    let value = std::env::var(variable).ok()?;
    (!value.trim().is_empty()).then_some(value)
}

/// What a saved secret is, for the encryption. `place` is such as `catalog.channel:1`.
pub(crate) fn purpose(name: &str, place: Option<&str>) -> String {
    format!("setting.value:{name}:{}", place.unwrap_or_default())
}

impl Declared {
    /// Without this, staff could never see or change it.
    fn check_added(&self, hooks: &Hooks) -> Result<(), CommandError> {
        let name = self.name;
        let missing = || CommandError::internal(format!("no module adds the setting {name}"));
        All::of(hooks)?.find(name).map(|_| ()).ok_or_else(missing)
    }

    /// Leaves out the places that cannot have a value. `None` if nothing is left, and the shop cannot have one either.
    fn allowed(&self, places: &[PlaceOf]) -> Option<(Vec<&'static str>, Vec<i64>)> {
        let allowed = places
            .iter()
            .filter(|(kind, id)| self.scope.allows(kind, *id));
        let allowed: (Vec<_>, Vec<_>) = allowed.copied().unzip();
        (self.scope.shop || !allowed.0.is_empty()).then_some(allowed)
    }

    /// The saved value that counts, or the default. `places` goes from the nearest to the farthest.
    async fn read(
        &self,
        db: impl PgExecutor<'_>,
        places: &[PlaceOf],
    ) -> Result<String, CommandError> {
        let Some((kinds, ids)) = self.allowed(places) else {
            return Ok(self.default().unwrap_or_default());
        };
        // Never kept in memory, so a change counts at once on every copy.
        let sql = "SELECT s.value FROM setting.value s
             LEFT JOIN unnest($2::text[], $3::bigint[]) WITH ORDINALITY AS p (kind, id, position)
                 ON p.kind = s.place_kind AND p.id = s.place_id
             WHERE s.name = $1 AND s.value IS NOT NULL
                 AND (s.place_kind IS NULL AND $4 OR p.position IS NOT NULL)
             ORDER BY p.position NULLS LAST";
        let rows = sqlx::query_scalar(sql).bind(self.name).bind(kinds);
        let values: Vec<String> = rows.bind(ids).bind(self.scope.shop).fetch_all(db).await?;
        for value in values {
            if self.mistake(&value).is_none() {
                return Ok(value);
            }
            // The module has changed its mind since then. The value itself is not for the log.
            tracing::warn!(setting = self.name, "a saved value does not fit any more");
        }
        Ok(self.default().unwrap_or_default())
    }
}

/// The Rust types of settings.
pub trait SettingValue: Sized {
    #[doc(hidden)]
    fn from_text(text: String) -> Result<Self, CommandError>;
}

impl SettingValue for bool {
    fn from_text(text: String) -> Result<Self, CommandError> {
        Ok(text == "true")
    }
}

impl SettingValue for i64 {
    fn from_text(text: String) -> Result<Self, CommandError> {
        let wrong = |_| CommandError::internal("a setting that was checked is not a number");
        text.parse().map_err(wrong)
    }
}

impl SettingValue for String {
    fn from_text(text: String) -> Result<Self, CommandError> {
        Ok(text)
    }
}

impl<T: SettingValue> Setting<T> {
    /// The value for the nearest of these places that has one, then the one of the shop, then the default. Give all places
    /// that you know, because the declaration says which ones count.
    pub async fn get(&self, database: &Database, places: &[PlaceOf]) -> Result<T, CommandError> {
        self.declared.check_added(database.hooks())?;
        T::from_text(self.declared.read(database.read(), places).await?)
    }

    /// The same in a command.
    pub async fn get_in(&self, tx: &mut Tx, places: &[PlaceOf]) -> Result<T, CommandError> {
        self.declared.check_added(tx.hooks())?;
        T::from_text(self.declared.read(tx.db(), places).await?)
    }
}

impl Secret {
    /// The value from the environment, which counts for all places that can have one. Without that, the saved one for the nearest of these places, and
    /// then the one of the shop. `None` if there is none. If the nearest one cannot be decrypted, this is an error: another password
    /// could be for another account.
    pub async fn get(
        &self,
        database: &Database,
        places: &[PlaceOf],
    ) -> Result<Option<SecretText>, CommandError> {
        self.declared.check_added(database.hooks())?;
        let Some((kinds, ids)) = self.declared.allowed(places) else {
            return Ok(None);
        };
        if let Some(value) = from_environment(&self.declared) {
            return Ok(Some(SecretText(value)));
        }
        let name = self.declared.name;
        let sql = "SELECT s.place_kind || ':' || s.place_id, s.sealed FROM setting.value s
             LEFT JOIN unnest($2::text[], $3::bigint[]) WITH ORDINALITY AS p (kind, id, position)
                 ON p.kind = s.place_kind AND p.id = s.place_id
             WHERE s.name = $1 AND s.sealed IS NOT NULL
                 AND (s.place_kind IS NULL AND $4 OR p.position IS NOT NULL)
             ORDER BY p.position NULLS LAST LIMIT 1";
        let row = sqlx::query_as(sql)
            .bind(name)
            .bind(kinds)
            .bind(ids)
            .bind(self.declared.scope.shop);
        let row: Option<(Option<String>, Vec<u8>)> = row.fetch_optional(database.read()).await?;
        let Some((place, sealed)) = row else {
            return Ok(None);
        };
        let purpose = purpose(name, place.as_deref());
        let text = database.encryption().decrypt(&purpose, &sealed)?;
        Ok(Some(SecretText(text)))
    }
}

/// A secret that a module has read. It cannot be turned into JSON, and `{:?}` does not show it.
#[derive(PartialEq, Eq)]
pub struct SecretText(String);

impl SecretText {
    /// Never write it to a log or a message.
    pub fn reveal(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for SecretText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SecretText(hidden)")
    }
}
