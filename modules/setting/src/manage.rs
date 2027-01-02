//! Staff see and change the settings.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use ecomminux_kernel::access::{Access, Permission};
use ecomminux_kernel::api::{Endpoint, Method, Read};
use ecomminux_kernel::command::{Command, CommandError, Problems, Tx, Version};

use crate::api::{EDIT, PlaceOf, VALUE, VIEW};
use crate::declare::{All, Declared, Form, LONGEST_TEXT};
use crate::read::{from_environment, purpose};

pub(crate) fn endpoints() -> Vec<Endpoint> {
    vec![
        Endpoint::read(
            "/settings",
            "Lists the settings with their values",
            Access::Needs(&VIEW),
            list,
        ),
        Endpoint::command::<SetSetting>(
            Method::Put,
            "/settings/{name}",
            "Changes a setting, for the whole shop or for one place",
        ),
        Endpoint::command::<ResetSetting>(
            Method::Delete,
            "/settings/{name}",
            "Removes the value of a setting, so that the one of the shop or the default counts again",
        ),
        Endpoint::command::<EncryptAgain>(
            Method::Post,
            "/secrets/encrypt-again",
            "Encrypts all saved secrets with the newest key",
        ),
        Endpoint::command_without_retry_key::<SetSecret>(
            Method::Put,
            "/secrets/{name}",
            "Saves a password or key of another service, which nobody can read afterwards",
            "the record of a retry key has a fingerprint of the input, from which a short password could be guessed",
        ),
    ]
}

/// Saves another value for the shop, or for one place.
#[derive(Serialize, Deserialize, JsonSchema)]
pub struct SetSetting {
    pub name: String,
    /// Such as `catalog.channel:1`. `None` for the whole shop.
    pub place: Option<String>,
    /// As text, such as `true` or `12`.
    pub value: String,
    /// The one that the caller read, or `None` if there was no value here.
    pub version: Option<Version>,
}

/// Saves a password or a key, encrypted. Nobody can read it afterwards.
#[derive(Deserialize, JsonSchema)]
pub struct SetSecret {
    pub name: String,
    /// Such as `catalog.channel:1`. `None` for the whole shop.
    pub place: Option<String>,
    pub value: String,
    /// The one that the caller read, or `None` if there was no value here.
    pub version: Option<Version>,
}

/// Encrypts all saved secrets with the first key, so that the other ones are not needed any more. Gives how many had another key.
#[derive(Serialize, Deserialize, JsonSchema)]
pub struct EncryptAgain {}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct EncryptedAgain {
    pub count: u32,
}

/// Removes a value, so that the one of the shop or the default counts again.
#[derive(Serialize, Deserialize, JsonSchema)]
pub struct ResetSetting {
    pub name: String,
    pub place: Option<String>,
    pub version: Version,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SavedSetting {
    /// Send it with the next change.
    pub version: Version,
}

type SavedPlace = Option<(String, i64)>;

fn find(tx: &Tx, name: &str) -> Result<Declared, CommandError> {
    let found = All::of(tx.hooks())?.find(name).copied();
    found.ok_or(CommandError::NotFound("setting"))
}

/// `None` is the whole shop. The error is the one for a text that is not a place.
fn read_place(place: Option<&str>) -> Result<SavedPlace, ()> {
    let Some(place) = place else {
        return Ok(None);
    };
    let (kind, id) = place.rsplit_once(':').ok_or(())?;
    let id = id.parse().map_err(|_| ())?;
    Ok(Some((kind.to_owned(), id)))
}

/// Refuses a place that cannot have a value, and says which ones can.
fn check_place(found: &Declared, place: Option<&str>) -> Result<SavedPlace, CommandError> {
    let scope = found.scope;
    let place = read_place(place).ok().filter(|place| match place {
        None => scope.shop,
        Some((kind, id)) => *id > 0 && scope.allows(kind, *id),
    });
    place.ok_or_else(|| {
        let only = if scope.shop { "" } else { "only " };
        let message = match (scope.kinds, scope.places) {
            ([], []) => "This setting is for the whole shop".to_owned(),
            ([], places) => format!("This setting is only for: {}", texts_of(places).join(", ")),
            (kinds, _) => format!(
                "Enter a kind and an ID, such as {}:1. The setting is {only}for: {}",
                kinds[0],
                kinds.join(", ")
            ),
        };
        let mut problems = Problems::default();
        problems.add("place", "invalid", message);
        CommandError::Invalid(problems)
    })
}

fn texts_of(places: &[PlaceOf]) -> Vec<String> {
    let text = |(kind, id): &PlaceOf| format!("{kind}:{id}");
    places.iter().map(text).collect()
}

/// The same text for each place, also if somebody writes `catalog.channel:01`.
fn text_of(place: &SavedPlace) -> Option<String> {
    let (kind, id) = place.as_ref()?;
    Some(format!("{kind}:{id}"))
}

/// Locks the saved value, and gives its ID and its version.
async fn lock(
    tx: &mut Tx,
    name: &str,
    place: &SavedPlace,
) -> Result<Option<(i64, Version)>, CommandError> {
    let (kind, id) = place.clone().unzip();
    let sql = "SELECT id, version FROM setting.value WHERE name = $1
         AND place_kind IS NOT DISTINCT FROM $2 AND place_id IS NOT DISTINCT FROM $3 FOR UPDATE";
    let row = sqlx::query_as(sql).bind(name).bind(kind).bind(id);
    Ok(row.fetch_optional(tx.db()).await?)
}

const CHANGED: CommandError = CommandError::Conflict("the setting has changed, so read it again");

/// Some settings need another permission too.
async fn find_to_change(tx: &mut Tx, name: &str) -> Result<Declared, CommandError> {
    let found = find(tx, name)?;
    if let Some(permission) = found.needs {
        tx.check_permission(permission).await?;
    }
    Ok(found)
}

impl Command for SetSetting {
    const NAME: &'static str = "setting.set_setting";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = SavedSetting;

    async fn run(&self, tx: &mut Tx) -> Result<SavedSetting, CommandError> {
        let found = find_to_change(tx, &self.name).await?;
        let place = check_place(&found, self.place.as_deref())?;
        if let Some(message) = found.mistake(&self.value) {
            let mut problems = Problems::default();
            problems.add("value", "invalid", message);
            return Err(CommandError::Invalid(problems));
        }
        let old = lock(tx, found.name, &place).await?;
        if old.map(|(_, version)| version) != self.version {
            return Err(CHANGED);
        }
        let (kind, id) = place.unzip();
        let (sql, is_new) = match old {
            Some(_) => (
                "UPDATE setting.value SET value = $4, sealed = NULL, version = nextval('setting.value_version')
                 WHERE name = $1 AND place_kind IS NOT DISTINCT FROM $2
                     AND place_id IS NOT DISTINCT FROM $3 RETURNING id, version",
                false,
            ),
            // Somebody else can be faster. Then this waits, and finds their row.
            None => (
                "INSERT INTO setting.value (name, place_kind, place_id, value, version)
                 VALUES ($1, $2, $3, $4, nextval('setting.value_version'))
                 ON CONFLICT ON CONSTRAINT value_place DO NOTHING RETURNING id, version",
                true,
            ),
        };
        let row = sqlx::query_as(sql).bind(found.name).bind(kind).bind(id);
        let saved: Option<(i64, Version)> = row.bind(&self.value).fetch_optional(tx.db()).await?;
        let (id, version) = saved.ok_or(CHANGED)?;
        tx.record(VALUE, id, if is_new { "created" } else { "edited" });
        Ok(SavedSetting { version })
    }
}

impl Command for SetSecret {
    const NAME: &'static str = "setting.set_secret";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = SavedSetting;

    async fn run(&self, tx: &mut Tx) -> Result<SavedSetting, CommandError> {
        let found = find_to_change(tx, &self.name).await?;
        let place = check_place(&found, self.place.as_deref())?;
        if !matches!(found.form, Form::Secret(_)) {
            return Err(CommandError::NotFound("secret"));
        }
        if from_environment(&found).is_some() {
            return Err(CommandError::Conflict(
                "this secret comes from the environment, so only the operator can change it",
            ));
        }
        let mut problems = Problems::default();
        let length = self.value.chars().count();
        let valid = !self.value.trim().is_empty() && length <= LONGEST_TEXT;
        let message = format!("Enter 1 to {LONGEST_TEXT} characters");
        problems.check(valid, "value", "invalid", &message);
        problems.into_result()?;
        let purpose = purpose(found.name, text_of(&place).as_deref());
        let sealed = tx.encryption().encrypt(&purpose, &self.value)?;
        let old = lock(tx, found.name, &place).await?;
        if old.map(|(_, version)| version) != self.version {
            return Err(CHANGED);
        }
        let (kind, id) = place.unzip();
        let (sql, action) = match old {
            Some(_) => (
                "UPDATE setting.value
                 SET value = NULL, sealed = $4, version = nextval('setting.value_version')
                 WHERE name = $1 AND place_kind IS NOT DISTINCT FROM $2
                     AND place_id IS NOT DISTINCT FROM $3 RETURNING id, version",
                "edited",
            ),
            None => (
                "INSERT INTO setting.value (name, place_kind, place_id, sealed)
                 VALUES ($1, $2, $3, $4)
                 ON CONFLICT ON CONSTRAINT value_place DO NOTHING RETURNING id, version",
                "created",
            ),
        };
        let row = sqlx::query_as(sql).bind(found.name).bind(kind).bind(id);
        let saved: Option<(i64, Version)> = row.bind(sealed).fetch_optional(tx.db()).await?;
        let (id, version) = saved.ok_or(CHANGED)?;
        tx.record(VALUE, id, action);
        Ok(SavedSetting { version })
    }
}

impl Command for EncryptAgain {
    const NAME: &'static str = "setting.encrypt_again";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = EncryptedAgain;

    async fn run(&self, tx: &mut Tx) -> Result<EncryptedAgain, CommandError> {
        // Also those of modules that are not there now.
        let sql = "SELECT id, name, place_kind || ':' || place_id, sealed FROM setting.value WHERE sealed IS NOT NULL
             ORDER BY id FOR UPDATE";
        let rows = sqlx::query_as(sql).fetch_all(tx.db());
        let rows: Vec<(i64, String, Option<String>, Vec<u8>)> = rows.await?;
        tx.nothing_to_record();
        let mut count = 0;
        for (id, name, place, sealed) in rows {
            let purpose = purpose(&name, place.as_deref());
            let keys = tx.encryption();
            let secret = keys.decrypt(&purpose, &sealed)?;
            if keys.is_newest(&sealed) {
                continue;
            }
            let sealed = keys.encrypt(&purpose, &secret)?;
            let sql = "UPDATE setting.value SET sealed = $2 WHERE id = $1";
            let update = sqlx::query(sql).bind(id).bind(sealed);
            update.execute(tx.db()).await?;
            tx.record(VALUE, id, "encrypted_again");
            count += 1;
        }
        Ok(EncryptedAgain { count })
    }
}

impl Command for ResetSetting {
    const NAME: &'static str = "setting.reset_setting";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        let found = find_to_change(tx, &self.name).await?;
        // Also a place that a new version of the module does not allow any more.
        let place = read_place(self.place.as_deref()).map_err(|()| CHANGED)?;
        let old = lock(tx, found.name, &place).await?;
        let (id, version) = old.ok_or(CHANGED)?;
        if version != self.version {
            return Err(CHANGED);
        }
        let sql = "DELETE FROM setting.value WHERE id = $1";
        sqlx::query(sql).bind(id).execute(tx.db()).await?;
        tx.record(VALUE, id, "reset");
        Ok(())
    }
}

#[derive(Deserialize, JsonSchema)]
struct NoInput {}

#[derive(Serialize, JsonSchema)]
struct Shown {
    name: &'static str,
    description: &'static str,
    /// `yes_no`, `number`, `text`, `word` or `secret`.
    form: &'static str,
    /// Only for a word.
    words: &'static [&'static str],
    /// Can the whole shop have a value?
    shop: bool,
    /// Each record of these kinds can have one.
    places: &'static [&'static str],
    /// If this is not empty, only these records can have one.
    only_in: Vec<String>,
    /// `None` for a secret.
    default: Option<String>,
    values: Vec<Value>,
    /// Only for a secret.
    variable: Option<&'static str>,
    /// `environment` or `database`. `None` if it is not set, and for all other settings.
    source: Option<&'static str>,
    /// The permission that is needed besides `setting.edit`.
    also_needs: Option<&'static str>,
}

#[derive(Serialize, JsonSchema)]
struct Value {
    /// As in the change log.
    id: i64,
    place: Option<String>,
    /// `None` for a secret.
    value: Option<String>,
    version: Version,
}

#[derive(Serialize, JsonSchema)]
struct ShownAll {
    settings: Vec<Shown>,
}

/// The last one says whether it is encrypted.
type Row = (String, i64, Option<String>, Option<String>, Version, bool);

async fn list(read: Read<NoInput>) -> Result<ShownAll, CommandError> {
    let sql = "SELECT name, id, place_kind || ':' || place_id, value, version, sealed IS NOT NULL
         FROM setting.value
         ORDER BY place_kind NULLS FIRST, place_id";
    let rows = sqlx::query_as(sql).fetch_all(read.database.read());
    let rows: Vec<Row> = rows.await?;
    let settings = All::of(read.database.hooks())?;
    let show = |one: &Declared| {
        let own = || rows.iter().filter(|row| row.0 == one.name);
        let is_secret = matches!(one.form, Form::Secret(_));
        let values = own().map(|(_, id, place, value, version, _)| Value {
            id: *id,
            place: place.clone(),
            // A setting that has become a secret can still have a plain value, which nobody may see.
            value: value.clone().filter(|_| !is_secret),
            version: *version,
        });
        let (form, words, variable) = match one.form {
            Form::YesNo(_) => ("yes_no", &[][..], None),
            Form::Number { .. } => ("number", &[][..], None),
            Form::Text { .. } => ("text", &[][..], None),
            Form::Word { words, .. } => ("word", words, None),
            Form::Secret(variable) => ("secret", &[][..], Some(variable)),
        };
        Shown {
            name: one.name,
            description: one.description,
            form,
            words,
            shop: one.scope.shop,
            places: one.scope.kinds,
            only_in: texts_of(one.scope.places),
            default: one.default(),
            values: values.collect(),
            variable,
            source: if from_environment(one).is_some() {
                Some("environment")
            } else if is_secret && own().any(|row| row.5) {
                Some("database")
            } else {
                None
            },
            also_needs: one.needs.map(Permission::name),
        }
    };
    Ok(ShownAll {
        settings: settings.list.iter().map(show).collect(),
    })
}
