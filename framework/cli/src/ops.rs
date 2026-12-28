//! The operator address: is this copy alive, is it ready, and what is it running?

use std::time::Duration;

use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Json, Router};
use ecomminux_http::{LimitStatus, Limits};
use ecomminux_kernel::cache::{Cache, CacheStatus};
use ecomminux_kernel::change::ReaderStatus;
use ecomminux_kernel::command::Database;
use ecomminux_kernel::index::IndexStatus;
use ecomminux_kernel::job::{JobStatus, ScheduleStatus};
use ecomminux_kernel::{ModuleStatus, Status};
use serde::Serialize;

use crate::config::Role;

const DATABASE_TIMEOUT: Duration = Duration::from_secs(2);

#[derive(Clone)]
pub(crate) struct Ops {
    pub(crate) role: Role,
    pub(crate) status: Status,
    pub(crate) database: Database,
    pub(crate) cache: Option<Cache>,
    pub(crate) limits: Option<Limits>,
}

#[derive(Serialize)]
struct Report {
    role: Role,
    ready: bool,
    database: &'static str,
    modules: Vec<ModuleStatus>,
    /// `null` when the database does not answer in time.
    readers: Option<Vec<ReaderStatus>>,
    /// `null` as for the readers.
    jobs: Option<Vec<JobStatus>>,
    /// `null` as for the readers.
    schedules: Option<Vec<ScheduleStatus>>,
    /// `null` as for the readers.
    indexes: Option<Vec<IndexStatus>>,
    /// `null` if this copy keeps no answers.
    cache: Option<CacheStatus>,
    /// `null` if this copy answers no requests.
    limits: Option<LimitStatus>,
}

pub(crate) fn router(ops: Ops) -> Router {
    Router::new()
        .route("/live", get(StatusCode::OK))
        .route("/ready", get(ready))
        .route("/status", get(status))
        .with_state(ops)
}

async fn ready(State(ops): State<Ops>) -> StatusCode {
    if ops.status.all_ready() && database_answers(&ops.database).await {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    }
}

async fn status(State(ops): State<Ops>) -> Json<Report> {
    let readers = tokio::time::timeout(DATABASE_TIMEOUT, ops.database.readers());
    let jobs = tokio::time::timeout(DATABASE_TIMEOUT, ops.database.jobs());
    let schedules = tokio::time::timeout(DATABASE_TIMEOUT, ops.database.schedules());
    let indexes = tokio::time::timeout(DATABASE_TIMEOUT, ops.database.indexes());
    let database = database_answers(&ops.database);
    let (database, readers, jobs, schedules, indexes) =
        tokio::join!(database, readers, jobs, schedules, indexes);
    Json(Report {
        role: ops.role,
        ready: database && ops.status.all_ready(),
        database: if database { "ok" } else { "unavailable" },
        modules: ops.status.modules(),
        readers: readers.ok().and_then(Result::ok),
        jobs: jobs.ok().and_then(Result::ok),
        schedules: schedules.ok().and_then(Result::ok),
        indexes: indexes.ok().and_then(Result::ok),
        cache: ops.cache.as_ref().map(Cache::status),
        limits: ops.limits.as_ref().map(Limits::status),
    })
}

async fn database_answers(database: &Database) -> bool {
    let query = sqlx::query("SELECT 1").execute(database.read());
    matches!(
        tokio::time::timeout(DATABASE_TIMEOUT, query).await,
        Ok(Ok(_))
    )
}
