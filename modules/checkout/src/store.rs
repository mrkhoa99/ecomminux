//! The only place with SQL.

use ecomminux_kernel::command::CommandError;
use sqlx::postgres::{PgConnection, PgExecutor};

/// Choices that nobody has changed for so long can be deleted, as carts are.
const KEPT_DAYS: i32 = 90;

/// How many old ones go when a new one comes.
const MOST_DELETED: i64 = 10;

/// What a buyer has chosen in a channel.
#[derive(Clone, Debug, Default, PartialEq, Eq, sqlx::FromRow)]
pub(crate) struct Choice {
    pub(crate) country: Option<String>,
    pub(crate) postcode: Option<String>,
    pub(crate) method: Option<String>,
    pub(crate) codes: Vec<String>,
}

#[derive(sqlx::FromRow)]
pub(crate) struct Saved {
    pub(crate) id: i64,
    #[sqlx(flatten)]
    pub(crate) choice: Choice,
}

pub(crate) async fn find(
    db: impl PgExecutor<'_>,
    owner: &str,
    channel: i64,
) -> Result<Option<Choice>, CommandError> {
    let sql = "SELECT country, postcode, method, codes FROM checkout.choice
         WHERE owner = $1 AND channel_id = $2";
    let row = sqlx::query_as(sql).bind(owner).bind(channel);
    Ok(row.fetch_optional(db).await?)
}

/// Nobody else can change it until the end of the command.
pub(crate) async fn lock(
    db: &mut PgConnection,
    owner: &str,
    channel: i64,
) -> Result<Option<Saved>, CommandError> {
    let sql = "SELECT id, country, postcode, method, codes FROM checkout.choice
         WHERE owner = $1 AND channel_id = $2 FOR UPDATE";
    let row = sqlx::query_as(sql).bind(owner).bind(channel);
    Ok(row.fetch_optional(db).await?)
}

/// Everything that an owner has chosen, with the channel of each.
pub(crate) async fn all(
    db: impl PgExecutor<'_>,
    owner: &str,
) -> Result<Vec<(i64, Choice)>, CommandError> {
    #[derive(sqlx::FromRow)]
    struct Row {
        channel_id: i64,
        #[sqlx(flatten)]
        choice: Choice,
    }
    let sql = "SELECT channel_id, country, postcode, method, codes FROM checkout.choice
         WHERE owner = $1 ORDER BY channel_id";
    let rows: Vec<Row> = sqlx::query_as(sql).bind(owner).fetch_all(db).await?;
    Ok(rows
        .into_iter()
        .map(|row| (row.channel_id, row.choice))
        .collect())
}

/// Locks all choices of an owner. Gives the channel of each.
pub(crate) async fn lock_all(
    db: &mut PgConnection,
    owner: &str,
) -> Result<Vec<(i64, Saved)>, CommandError> {
    let sql = "SELECT channel_id, id, country, postcode, method, codes FROM checkout.choice
         WHERE owner = $1 ORDER BY channel_id FOR UPDATE";
    type Row = (
        i64,
        i64,
        Option<String>,
        Option<String>,
        Option<String>,
        Vec<String>,
    );
    let rows: Vec<Row> = sqlx::query_as(sql).bind(owner).fetch_all(db).await?;
    let saved = |(channel, id, country, postcode, method, codes): Row| {
        let choice = Choice {
            country,
            postcode,
            method,
            codes,
        };
        (channel, Saved { id, choice })
    };
    Ok(rows.into_iter().map(saved).collect())
}

/// Adds an empty row. If another request of the same buyer is faster, this waits for it, and locks its row.
pub(crate) async fn add_or_lock(
    db: &mut PgConnection,
    owner: &str,
    channel: i64,
) -> Result<Saved, CommandError> {
    let sql = "INSERT INTO checkout.choice (owner, channel_id) VALUES ($1, $2)
         ON CONFLICT ON CONSTRAINT choice_owner DO UPDATE SET changed_at = clock_timestamp()
         RETURNING id, country, postcode, method, codes";
    let row = sqlx::query_as(sql).bind(owner).bind(channel);
    Ok(row.fetch_one(db).await?)
}

pub(crate) async fn save(
    db: &mut PgConnection,
    id: i64,
    choice: &Choice,
) -> Result<(), CommandError> {
    let sql = "UPDATE checkout.choice SET country = $2, postcode = $3, method = $4, codes = $5,
         changed_at = clock_timestamp() WHERE id = $1";
    let row = sqlx::query(sql).bind(id).bind(&choice.country);
    let row = row.bind(&choice.postcode).bind(&choice.method);
    row.bind(&choice.codes).execute(db).await?;
    Ok(())
}

pub(crate) async fn delete(db: &mut PgConnection, id: i64) -> Result<(), CommandError> {
    let sql = "DELETE FROM checkout.choice WHERE id = $1";
    sqlx::query(sql).bind(id).execute(db).await?;
    Ok(())
}

/// Deletes some that nobody has changed for a long time, and gives their IDs. It never waits for somebody who holds one.
pub(crate) async fn delete_old(db: &mut PgConnection) -> Result<Vec<i64>, CommandError> {
    let sql = "DELETE FROM checkout.choice WHERE id IN (
             SELECT id FROM checkout.choice WHERE changed_at < now() - make_interval(days => $1)
             ORDER BY changed_at LIMIT $2 FOR UPDATE SKIP LOCKED
         ) RETURNING id";
    let rows = sqlx::query_scalar(sql).bind(KEPT_DAYS).bind(MOST_DELETED);
    Ok(rows.fetch_all(db).await?)
}
