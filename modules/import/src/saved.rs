//! Imports that staff save, to run them again and again.

use ecomminux_kernel::access::{Access, Caller};
use ecomminux_kernel::api::{Page, PageRequest, Read};
use ecomminux_kernel::command::{Command, CommandError, Problems, Tx, Version};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sqlx::types::Json;

use crate::api::{EDIT, IMPORT, SAVED, StartedImport};
use crate::input::{
    Fields, as_json, caller_for_later, check_address, check_load, encrypt, machine,
};
use crate::show::NoInput;
use crate::start::start_next;

/// Saves an import. The nightly one runs with the permissions of whoever saved it last.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct AddSaved {
    pub name: String,
    /// See [`StartImport`](crate::api::StartImport).
    pub load: String,
    pub fields: Option<Fields>,
    pub address: String,
    pub nightly: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct EditSaved {
    pub id: i64,
    pub name: String,
    pub load: String,
    pub fields: Option<Fields>,
    /// Without it, the address stays, because nobody can read it again.
    pub address: Option<String>,
    pub nightly: bool,
    pub version: Version,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, JsonSchema)]
pub struct RemoveSaved {
    pub id: i64,
}

/// Starts it now, with the permissions of whoever does this.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, JsonSchema)]
pub struct RunSaved {
    pub id: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SavedVersion {
    pub id: i64,
    /// Send it with the next change.
    pub version: Version,
}

fn check_name(name: &str, problems: &mut Problems) {
    let length = name.trim().chars().count();
    let valid = (1..=100).contains(&length) && !name.contains(char::is_control);
    let message = "Enter a name with 1 to 100 characters";
    problems.check(valid, "name", "invalid", message);
}

/// Two with the same name.
fn taken(error: sqlx::Error) -> CommandError {
    let is_name = |error: &sqlx::Error| {
        let error = error.as_database_error();
        error.is_some_and(|error| error.constraint() == Some("saved_name"))
    };
    if !is_name(&error) {
        return error.into();
    }
    let mut problems = Problems::default();
    problems.add("name", "taken", "Another saved import has this name");
    CommandError::Invalid(problems)
}

impl Command for AddSaved {
    const NAME: &'static str = "import.add_saved";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = SavedVersion;

    fn validate(&self, problems: &mut Problems) {
        check_name(&self.name, problems);
        check_address(&self.address, problems);
    }

    async fn run(&self, tx: &mut Tx) -> Result<SavedVersion, CommandError> {
        let fields = self.fields.clone().unwrap_or_default();
        check_load(tx, &self.load, &fields).await?;
        let caller = caller_for_later(tx)?;
        let address = encrypt(tx, &self.address)?;
        let add = sqlx::query_as(
            "INSERT INTO import.saved (name, load, fields, address, machine, nightly, caller)
             VALUES ($1, $2, $3, $4, $5, $6, $7) RETURNING id, version",
        );
        let add = add.bind(self.name.trim()).bind(&self.load);
        let add = add.bind(as_json(&fields)).bind(address);
        let add = add.bind(machine(&self.address)).bind(self.nightly);
        let added = add.bind(caller).fetch_one(tx.db()).await;
        let (id, version) = added.map_err(taken)?;
        tx.record(SAVED, id, "added");
        Ok(SavedVersion { id, version })
    }
}

impl Command for EditSaved {
    const NAME: &'static str = "import.edit_saved";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = SavedVersion;

    fn validate(&self, problems: &mut Problems) {
        check_name(&self.name, problems);
        if let Some(address) = &self.address {
            check_address(address, problems);
        }
    }

    async fn run(&self, tx: &mut Tx) -> Result<SavedVersion, CommandError> {
        let find = "SELECT version FROM import.saved WHERE id = $1 FOR UPDATE";
        let find = sqlx::query_scalar(find).bind(self.id);
        let version: Option<Version> = find.fetch_optional(tx.db()).await?;
        let version = version.ok_or(CommandError::NotFound("saved import"))?;
        self.version.check(version)?;
        let fields = self.fields.clone().unwrap_or_default();
        check_load(tx, &self.load, &fields).await?;
        let caller = caller_for_later(tx)?;
        let address = self.address.as_deref();
        let machine = address.and_then(machine);
        let address = address.map(|address| encrypt(tx, address)).transpose()?;
        let edit = sqlx::query_scalar(
            "UPDATE import.saved SET name = $2, load = $3, fields = $4, address = coalesce($5, address),
                 machine = coalesce($6, machine), nightly = $7, caller = $8, version = version + 1
             WHERE id = $1 RETURNING version",
        );
        let edit = edit.bind(self.id).bind(self.name.trim()).bind(&self.load);
        let edit = edit.bind(as_json(&fields)).bind(address).bind(machine);
        let edited = edit.bind(self.nightly).bind(caller);
        let version = edited.fetch_one(tx.db()).await.map_err(taken)?;
        tx.record(SAVED, self.id, "edited");
        Ok(SavedVersion {
            id: self.id,
            version,
        })
    }
}

impl Command for RemoveSaved {
    const NAME: &'static str = "import.remove_saved";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        // An import that has begun goes on.
        let sql = "DELETE FROM import.saved WHERE id = $1";
        let done = sqlx::query(sql).bind(self.id).execute(tx.db()).await?;
        if done.rows_affected() == 0 {
            return Err(CommandError::NotFound("saved import"));
        }
        tx.record(SAVED, self.id, "removed");
        Ok(())
    }
}

impl Command for RunSaved {
    const NAME: &'static str = "import.run_saved";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = StartedImport;

    async fn run(&self, tx: &mut Tx) -> Result<StartedImport, CommandError> {
        let find = "SELECT load, fields FROM import.saved WHERE id = $1 FOR SHARE";
        let find = sqlx::query_as(find).bind(self.id);
        let found: Option<(String, Json<Fields>)> = find.fetch_optional(tx.db()).await?;
        let (load, Json(fields)) = found.ok_or(CommandError::NotFound("saved import"))?;
        check_load(tx, &load, &fields).await?;
        let caller = caller_for_later(tx)?;
        let sql = "INSERT INTO import.import (saved, load, fields, caller, address)
             SELECT id, load, fields, $2, address FROM import.saved WHERE id = $1
             ON CONFLICT DO NOTHING RETURNING id";
        let start = sqlx::query_scalar(sql).bind(self.id).bind(caller);
        let id: Option<i64> = start.fetch_optional(tx.db()).await?;
        let id = id.ok_or(CommandError::Conflict("it is running already"))?;
        tx.record(IMPORT, id, "started");
        start_next(tx, &load).await?;
        Ok(StartedImport { id })
    }
}

#[derive(Serialize, JsonSchema)]
pub(crate) struct Shown {
    id: i64,
    name: String,
    load: String,
    fields: Fields,
    /// Not the whole address, because it can have a password in it.
    machine: String,
    nightly: bool,
    /// Whose permissions it has, such as `app 12`.
    runs_as: String,
    #[schemars(extend("x-personal" = true))]
    #[serde(skip_serializing_if = "Option::is_none")]
    runs_as_name: Option<String>,
    /// Its newest import, if it is still in the list.
    last_import: Option<Last>,
    version: Version,
}

#[derive(Serialize, JsonSchema)]
struct Last {
    id: i64,
    state: String,
}

#[derive(sqlx::FromRow)]
struct Row {
    id: i64,
    name: String,
    load: String,
    fields: Json<Fields>,
    machine: String,
    nightly: bool,
    caller: String,
    version: Version,
    last_id: Option<i64>,
    last_state: Option<String>,
}

pub(crate) async fn list(
    read: Read<NoInput>,
    page: PageRequest,
) -> Result<Page<Shown>, CommandError> {
    let sql = "SELECT s.id, name, s.load, s.fields, machine, nightly, s.caller, version,
             last.id AS last_id, last.state AS last_state
         FROM import.saved s LEFT JOIN LATERAL (
             SELECT id, state FROM import.import WHERE saved = s.id ORDER BY id DESC LIMIT 1) last ON true
         WHERE s.id > $1 ORDER BY s.id LIMIT $2";
    let rows = sqlx::query_as(sql).bind(page.after()?.unwrap_or(0_i64));
    let rows = rows.bind(page.one_more()).fetch_all(read.database.read());
    let rows: Vec<Row> = rows.await?;
    let who: Vec<_> = rows.iter().map(|row| caller_text(&row.caller)).collect();
    let ids: Vec<_> = who.iter().filter_map(|who| Caller::id_in(who)).collect();
    let names = read.database.caller_names(&ids).await?;
    let shown = rows.into_iter().zip(who).map(|(row, runs_as)| Shown {
        id: row.id,
        name: row.name,
        load: row.load,
        fields: row.fields.0,
        machine: row.machine,
        nightly: row.nightly,
        runs_as_name: Caller::id_in(&runs_as).and_then(|id| names.get(&id).cloned()),
        runs_as,
        last_import: (row.last_id.zip(row.last_state)).map(|(id, state)| Last { id, state }),
        version: row.version,
    });
    Ok(Page::new(shown.collect(), &page, |one: &Shown| one.id))
}

/// Without the key, as everywhere else.
pub(crate) fn caller_text(saved: &str) -> String {
    let caller = Caller::from_earlier(saved);
    caller.map(|caller| caller.to_string()).unwrap_or_default()
}
