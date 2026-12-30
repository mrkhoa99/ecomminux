//! The only place with SQL.

use ecomminux_kernel::command::{CommandError, Tx};
use sqlx::postgres::{PgConnection, PgExecutor};

/// A cart that nobody has changed for so long can be deleted.
const KEPT_DAYS: i32 = 90;

/// How many old carts go when a new one comes.
const MOST_DELETED: i64 = 10;

/// What a buyer wants. Nothing says yet that it can be bought.
#[derive(Clone, Copy, Debug, PartialEq, Eq, sqlx::FromRow)]
#[non_exhaustive]
pub struct CartLine {
    pub variant: i64,
    /// Above zero.
    pub quantity: i64,
}

/// A cart that nobody else can change until the end of the command.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct LockedCart {
    pub id: i64,
    /// In the order in which they were added.
    pub lines: Vec<CartLine>,
}

/// The cart of the caller in a channel, or `None` if there is none. Nobody can change it until the command ends, so an order has
/// exactly these lines. It can be empty.
pub async fn lock_cart(tx: &mut Tx, channel: i64) -> Result<Option<LockedCart>, CommandError> {
    let owner = tx.caller().to_string();
    let Some(id) = lock(tx.db(), &owner, channel).await? else {
        return Ok(None);
    };
    let lines = lines(tx.db(), id).await?;
    Ok(Some(LockedCart { id, lines }))
}

pub(crate) async fn lock(
    db: &mut PgConnection,
    owner: &str,
    channel: i64,
) -> Result<Option<i64>, CommandError> {
    let sql = "SELECT id FROM cart.cart WHERE owner = $1 AND channel_id = $2 FOR UPDATE";
    let row = sqlx::query_scalar(sql).bind(owner).bind(channel);
    Ok(row.fetch_optional(db).await?)
}

/// Locks the cart, or adds it. Says whether it is new.
pub(crate) async fn lock_or_add(
    db: &mut PgConnection,
    owner: &str,
    channel: i64,
) -> Result<(i64, bool), CommandError> {
    if let Some(id) = lock(&mut *db, owner, channel).await? {
        return Ok((id, false));
    }
    // Another request of the same buyer can be faster. Then this waits for it, and locks its cart.
    let sql = "INSERT INTO cart.cart (owner, channel_id) VALUES ($1, $2)
         ON CONFLICT ON CONSTRAINT cart_owner DO UPDATE SET changed_at = clock_timestamp()
         RETURNING id";
    let row = sqlx::query_scalar(sql).bind(owner).bind(channel);
    Ok((row.fetch_one(db).await?, true))
}

/// Locks all carts of an owner. Gives the ID and the channel of each.
pub(crate) async fn lock_all(
    db: &mut PgConnection,
    owner: &str,
) -> Result<Vec<(i64, i64)>, CommandError> {
    let sql = "SELECT id, channel_id FROM cart.cart WHERE owner = $1
         ORDER BY channel_id FOR UPDATE";
    Ok(sqlx::query_as(sql).bind(owner).fetch_all(db).await?)
}

/// The channel and the lines of each cart of an owner.
pub(crate) async fn all_lines(
    db: impl PgExecutor<'_>,
    owner: &str,
) -> Result<Vec<(i64, i64, i64)>, CommandError> {
    let sql = "SELECT c.channel_id, l.variant_id, l.quantity
         FROM cart.cart c JOIN cart.line l ON l.cart_id = c.id
         WHERE c.owner = $1 ORDER BY c.channel_id, l.id";
    Ok(sqlx::query_as(sql).bind(owner).fetch_all(db).await?)
}

/// With its lines.
pub(crate) async fn delete(db: &mut PgConnection, id: i64) -> Result<(), CommandError> {
    let sql = "DELETE FROM cart.cart WHERE id = $1";
    sqlx::query(sql).bind(id).execute(db).await?;
    Ok(())
}

pub(crate) async fn touch(db: &mut PgConnection, id: i64) -> Result<(), CommandError> {
    let sql = "UPDATE cart.cart SET changed_at = clock_timestamp() WHERE id = $1";
    sqlx::query(sql).bind(id).execute(db).await?;
    Ok(())
}

/// Deletes some carts that nobody has changed for a long time, and gives their IDs. It never waits for somebody who holds one.
pub(crate) async fn delete_old(db: &mut PgConnection) -> Result<Vec<i64>, CommandError> {
    let sql = "DELETE FROM cart.cart WHERE id IN (
             SELECT id FROM cart.cart WHERE changed_at < now() - make_interval(days => $1)
             ORDER BY changed_at LIMIT $2 FOR UPDATE SKIP LOCKED
         ) RETURNING id";
    let rows = sqlx::query_scalar(sql).bind(KEPT_DAYS).bind(MOST_DELETED);
    Ok(rows.fetch_all(db).await?)
}

pub(crate) async fn lines(
    db: impl PgExecutor<'_>,
    cart: i64,
) -> Result<Vec<CartLine>, CommandError> {
    let sql = "SELECT variant_id AS variant, quantity FROM cart.line WHERE cart_id = $1
         ORDER BY id";
    Ok(sqlx::query_as(sql).bind(cart).fetch_all(db).await?)
}

/// The lines of a buyer. One statement, so that no change comes in between.
pub(crate) async fn lines_of(
    db: impl PgExecutor<'_>,
    owner: &str,
    channel: i64,
) -> Result<Vec<CartLine>, CommandError> {
    let sql = "SELECT l.variant_id AS variant, l.quantity
         FROM cart.cart c JOIN cart.line l ON l.cart_id = c.id
         WHERE c.owner = $1 AND c.channel_id = $2 ORDER BY l.id";
    let rows = sqlx::query_as(sql).bind(owner).bind(channel);
    Ok(rows.fetch_all(db).await?)
}

/// Adds a line, or gives it another number of pieces.
pub(crate) async fn save_line(
    db: &mut PgConnection,
    cart: i64,
    line: CartLine,
) -> Result<(), CommandError> {
    let sql = "INSERT INTO cart.line (cart_id, variant_id, quantity) VALUES ($1, $2, $3)
         ON CONFLICT ON CONSTRAINT line_variant DO UPDATE SET quantity = excluded.quantity";
    let save = sqlx::query(sql).bind(cart).bind(line.variant);
    save.bind(line.quantity).execute(db).await?;
    Ok(())
}

/// Removes one line, or all with `None`.
pub(crate) async fn remove_lines(
    db: &mut PgConnection,
    cart: i64,
    variant: Option<i64>,
) -> Result<(), CommandError> {
    let sql =
        "DELETE FROM cart.line WHERE cart_id = $1 AND ($2::bigint IS NULL OR variant_id = $2)";
    let remove = sqlx::query(sql).bind(cart).bind(variant);
    remove.execute(db).await?;
    Ok(())
}
