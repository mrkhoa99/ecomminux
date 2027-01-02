//! What staff see of the imports.

use std::time::{Duration, UNIX_EPOCH};

use ecomminux_kernel::access::{Access, Caller};
use ecomminux_kernel::api::{Page, PageRequest, Read, Time};
use ecomminux_kernel::command::{CommandError, Problems};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::types::Json;
use sqlx::{Postgres, QueryBuilder};

use crate::input::Fields;
use crate::saved::caller_text;

const STATES: [&str; 6] = [
    "waiting",
    "fetching",
    "running",
    "done",
    "cancelled",
    "failed",
];

#[derive(Deserialize, JsonSchema)]
pub(crate) struct NoInput {}

#[derive(Serialize, JsonSchema)]
pub(crate) struct Loads {
    loads: Vec<Offered>,
}

#[derive(Serialize, JsonSchema)]
struct Offered {
    name: &'static str,
    fields: Vec<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    permission: Option<&'static str>,
}

pub(crate) async fn loads(read: Read<NoInput>) -> Result<Loads, CommandError> {
    let loads = read.database.loads().iter().map(|load| Offered {
        name: load.name(),
        fields: load.fields().to_vec(),
        permission: match load.access() {
            Access::Needs(permission) => Some(permission.name()),
            Access::Public => None,
        },
    });
    Ok(Loads {
        loads: loads.collect(),
    })
}

#[derive(Deserialize, JsonSchema)]
pub(crate) struct Search {
    /// How far it is.
    #[schemars(extend("enum" = STATES))]
    state: Option<String>,
    /// The name of a kind of file, such as `catalog.load_product`.
    load: Option<String>,
    /// The ID of a saved import.
    saved: Option<i64>,
}

#[derive(Serialize, JsonSchema)]
pub(crate) struct Import {
    id: i64,
    saved: Option<i64>,
    load: String,
    fields: Fields,
    state: String,
    /// It stops soon.
    cancelling: bool,
    percent: i16,
    /// The last line of the file that is done.
    line: i32,
    added: i32,
    changed: i32,
    unchanged: i32,
    refused: i32,
    /// Why it failed.
    #[serde(skip_serializing_if = "Option::is_none")]
    code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    reason: Option<String>,
    started_by: String,
    #[schemars(extend("x-personal" = true))]
    #[serde(skip_serializing_if = "Option::is_none")]
    started_by_name: Option<String>,
    created_at: Time,
    began_at: Option<Time>,
    ended_at: Option<Time>,
}

#[derive(sqlx::FromRow)]
struct Row {
    id: i64,
    saved: Option<i64>,
    load: String,
    fields: Json<Fields>,
    caller: String,
    state: String,
    cancel: bool,
    percent: i16,
    line: i32,
    added: i32,
    changed: i32,
    unchanged: i32,
    refused: i32,
    code: Option<String>,
    reason: Option<String>,
    created_at: i64,
    began_at: Option<i64>,
    ended_at: Option<i64>,
}

const SELECT: &str = "SELECT id, saved, load, fields, caller, state, cancel, percent, line, added, changed, unchanged,
         refused, code, reason, (extract(epoch FROM created_at) * 1000000)::bigint AS created_at,
         (extract(epoch FROM began_at) * 1000000)::bigint AS began_at,
         (extract(epoch FROM ended_at) * 1000000)::bigint AS ended_at
     FROM import.import WHERE ";

/// From microseconds since 1970.
fn time(microseconds: i64) -> Time {
    Time(UNIX_EPOCH + Duration::from_micros(microseconds.unsigned_abs()))
}

async fn find<I>(
    read: &Read<I>,
    mut sql: QueryBuilder<Postgres>,
) -> Result<Vec<Import>, CommandError> {
    let rows: Vec<Row> = sql.build_query_as().fetch_all(read.database.read()).await?;
    let ids: Vec<_> = rows
        .iter()
        .filter_map(|row| Caller::id_in(&caller_text(&row.caller)))
        .collect();
    let names = read.database.caller_names(&ids).await?;
    let show = |row: Row| {
        let started_by = caller_text(&row.caller);
        Import {
            id: row.id,
            saved: row.saved,
            load: row.load,
            fields: row.fields.0,
            cancelling: row.cancel && row.ended_at.is_none(),
            state: row.state,
            percent: row.percent,
            line: row.line,
            added: row.added,
            changed: row.changed,
            unchanged: row.unchanged,
            refused: row.refused,
            code: row.code,
            reason: row.reason,
            started_by_name: Caller::id_in(&started_by).and_then(|id| names.get(&id).cloned()),
            started_by,
            created_at: time(row.created_at),
            began_at: row.began_at.map(time),
            ended_at: row.ended_at.map(time),
        }
    };
    Ok(rows.into_iter().map(show).collect())
}

pub(crate) async fn list(
    read: Read<Search>,
    page: PageRequest,
) -> Result<Page<Import>, CommandError> {
    let Search { state, load, saved } = &read.input;
    let mut problems = Problems::default();
    let known = state.as_deref().is_none_or(|state| STATES.contains(&state));
    let message = format!("Enter one of these: {}", STATES.join(", "));
    problems.check(known, "state", "invalid", &message);
    problems.into_result()?;
    let mut sql = QueryBuilder::new(SELECT);
    sql.push("id < ")
        .push_bind(page.after()?.unwrap_or(i64::MAX));
    if let Some(state) = state {
        sql.push(" AND state = ").push_bind(state.clone());
    }
    if let Some(load) = load {
        sql.push(" AND load = ").push_bind(load.clone());
    }
    if let Some(saved) = saved {
        sql.push(" AND saved = ").push_bind(*saved);
    }
    sql.push(" ORDER BY id DESC LIMIT ")
        .push_bind(page.one_more());
    let imports = find(&read, sql).await?;
    Ok(Page::new(imports, &page, |import: &Import| import.id))
}

#[derive(Deserialize, JsonSchema)]
pub(crate) struct One {
    id: i64,
}

pub(crate) async fn one(read: Read<One>) -> Result<Import, CommandError> {
    let mut sql = QueryBuilder::new(SELECT);
    sql.push("id = ").push_bind(read.input.id);
    let found = find(&read, sql).await?;
    found
        .into_iter()
        .next()
        .ok_or(CommandError::NotFound("import"))
}

#[derive(Serialize, sqlx::FromRow, JsonSchema)]
pub(crate) struct Refused {
    line: i32,
    /// `null` if the line has none, or cannot be read.
    key: Option<String>,
    code: String,
    detail: String,
    #[schemars(extend("x-personal" = false))]
    #[serde(skip_serializing_if = "Option::is_none")]
    problems: Option<Value>,
}

pub(crate) async fn refused(
    read: Read<One>,
    page: PageRequest,
) -> Result<Page<Refused>, CommandError> {
    let db = read.database.read();
    let exists = "SELECT EXISTS (SELECT FROM import.import WHERE id = $1)";
    let exists = sqlx::query_scalar(exists).bind(read.input.id);
    if !exists.fetch_one(db).await? {
        return Err(CommandError::NotFound("import"));
    }
    let sql = "SELECT line, key, code, detail, problems FROM import.refused
         WHERE import = $1 AND line > $2 ORDER BY line LIMIT $3";
    let lines = sqlx::query_as(sql).bind(read.input.id);
    let lines = lines.bind(page.after()?.unwrap_or(0_i32));
    let lines = lines.bind(page.one_more()).fetch_all(db).await?;
    Ok(Page::new(lines, &page, |line: &Refused| line.line))
}
