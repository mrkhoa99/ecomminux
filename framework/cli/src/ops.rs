//! The operator address: is this copy alive, is it ready, and what is it running?

use std::time::Duration;

use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Json, Router};
use ecomminux_kernel::{ModuleStatus, Status};
use serde::Serialize;
use sqlx::PgPool;

use crate::config::Role;

const DATABASE_TIMEOUT: Duration = Duration::from_secs(2);

#[derive(Clone)]
pub(crate) struct Ops {
    pub(crate) role: Role,
    pub(crate) status: Status,
    pub(crate) database: PgPool,
}

#[derive(Serialize)]
struct Report {
    role: Role,
    ready: bool,
    database: &'static str,
    modules: Vec<ModuleStatus>,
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
    let database = database_answers(&ops.database).await;
    Json(Report {
        role: ops.role,
        ready: database && ops.status.all_ready(),
        database: if database { "ok" } else { "unavailable" },
        modules: ops.status.modules(),
    })
}

async fn database_answers(database: &PgPool) -> bool {
    let query = sqlx::query("SELECT 1").execute(database);
    matches!(
        tokio::time::timeout(DATABASE_TIMEOUT, query).await,
        Ok(Ok(_))
    )
}
