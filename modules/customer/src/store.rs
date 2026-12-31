//! The only place with SQL.

use std::time::Duration;

use ecomminux_kernel::access::SessionOwner;
use ecomminux_kernel::command::{CommandError, Version};
use ecomminux_kernel::secret::{fingerprint, random_text};
use sqlx::postgres::{PgConnection, PgExecutor};
use sqlx::{Connection, QueryBuilder};

use crate::address::Address;
use crate::queries::{ListedCustomer, ListedGroup, Me};

/// How many old resets or sessions go when a new one comes.
const MOST_DELETED: i64 = 10;

/// Known devices of one customer.
const MOST_DEVICES: i64 = 5;
/// The text of a known device begins with it.
const DEVICE_START: &str = "ecomminux_customer_device_";

/// What a sign-in needs to know.

// Not `Debug`, because the hash helps somebody who guesses.
#[derive(sqlx::FromRow)]
pub(crate) struct Account {
    pub(crate) id: i64,
    pub(crate) password: String,
    /// After 10 wrong passwords in a row, for 15 minutes. A known device has its own.
    pub(crate) blocked: bool,
    /// The known device that asks.
    pub(crate) device: Option<i64>,
}

/// Gives nothing if the address has an account.
pub(crate) async fn add_account(
    db: &mut PgConnection,
    email: &str,
    name: &str,
    password: &str,
) -> Result<Option<i64>, CommandError> {
    let sql = "INSERT INTO customer.account (email, name, password) VALUES ($1, $2, $3)
         ON CONFLICT ON CONSTRAINT account_email DO NOTHING RETURNING id";
    let row = sqlx::query_scalar(sql).bind(email).bind(name);
    Ok(row.bind(password).fetch_optional(db).await?)
}

/// `device` is the text of the device, if it has one.
pub(crate) async fn by_email(
    db: impl PgExecutor<'_>,
    email: &str,
    device: Option<&str>,
) -> Result<Option<Account>, CommandError> {
    let sql = "SELECT a.id, a.password, d.id AS device, coalesce(o.failures >= 10
             AND o.failed_at > clock_timestamp() - interval '15 minutes', false) AS blocked
         FROM customer.account a
         LEFT JOIN customer.device d ON d.account_id = a.id AND d.fingerprint = $2,
         LATERAL (SELECT CASE WHEN d.id IS NULL THEN a.failures ELSE d.failures END AS failures,
             CASE WHEN d.id IS NULL THEN a.failed_at ELSE d.failed_at END AS failed_at) o
         WHERE a.email = $1";
    let row = sqlx::query_as(sql)
        .bind(email)
        .bind(device.map(fingerprint));
    Ok(row.fetch_optional(db).await?)
}

/// Nobody else can sign in, count a wrong password or change the password until the end of the command.
pub(crate) async fn lock(
    db: &mut PgConnection,
    id: i64,
    device: Option<i64>,
) -> Result<Account, CommandError> {
    let sql = "SELECT id, password, NULL::bigint AS device, coalesce(failures >= 10
             AND failed_at > clock_timestamp() - interval '15 minutes', false) AS blocked
         FROM customer.account WHERE id = $1 FOR UPDATE";
    let found = sqlx::query_as(sql)
        .bind(id)
        .fetch_optional(&mut *db)
        .await?;
    let mut account: Account = found.ok_or(CommandError::NotFound("customer"))?;
    let sql = "SELECT id, coalesce(failures >= 10
             AND failed_at > clock_timestamp() - interval '15 minutes', false)
         FROM customer.device WHERE id = $1 AND account_id = $2 FOR UPDATE";
    let row = sqlx::query_as(sql).bind(device).bind(id);
    // It can have been forgotten meanwhile.
    if let Some((device, blocked)) = row.fetch_optional(db).await? {
        account.device = Some(device);
        account.blocked = blocked;
    }
    Ok(account)
}

pub(crate) async fn lock_by_email(
    db: &mut PgConnection,
    email: &str,
) -> Result<Option<i64>, CommandError> {
    let sql = "SELECT id FROM customer.account WHERE email = $1 FOR UPDATE";
    let row = sqlx::query_scalar(sql).bind(email);
    Ok(row.fetch_optional(db).await?)
}

/// Says false, and counts nothing, if the account or the known device is blocked already. An account that does not exist is too.
pub(crate) async fn count_failure(
    db: &mut PgConnection,
    id: i64,
    device: Option<i64>,
) -> Result<bool, CommandError> {
    let of_device = "UPDATE customer.device SET failed_at = clock_timestamp(), failures = CASE
             WHEN failed_at > clock_timestamp() - interval '15 minutes' THEN failures + 1 ELSE 1 END
         WHERE id = $1 AND (failures < 10 OR failed_at <= clock_timestamp() - interval '15 minutes')";
    let of_strangers = "UPDATE customer.account SET failed_at = clock_timestamp(), failures = CASE
             WHEN failed_at > clock_timestamp() - interval '15 minutes' THEN failures + 1 ELSE 1 END
         WHERE id = $1 AND (failures < 10 OR failed_at <= clock_timestamp() - interval '15 minutes')";
    let count = match device {
        Some(device) => sqlx::query(of_device).bind(device),
        None => sqlx::query(of_strangers).bind(id),
    };
    Ok(count.execute(db).await?.rows_affected() > 0)
}

/// Remembers the device of somebody who has just shown who they are. Gives its ID and the text that it keeps. Only the fingerprint
/// is saved. The command must hold the lock of the account.
pub(crate) async fn add_device(
    db: &mut PgConnection,
    id: i64,
) -> Result<(i64, String), CommandError> {
    // Each one can guess for itself, so there must not be many.
    let sql = "DELETE FROM customer.device WHERE account_id = $1 AND id NOT IN (
             SELECT id FROM customer.device WHERE account_id = $1 ORDER BY used_at DESC, id DESC LIMIT $2)";
    let delete = sqlx::query(sql).bind(id).bind(MOST_DEVICES - 1);
    delete.execute(&mut *db).await?;
    let sql = "DELETE FROM customer.device WHERE id IN (
             SELECT id FROM customer.device WHERE used_at < now() - interval '1 year'
             ORDER BY used_at LIMIT $1 FOR UPDATE SKIP LOCKED)";
    sqlx::query(sql)
        .bind(MOST_DELETED)
        .execute(&mut *db)
        .await?;
    let text = random_text(DEVICE_START)?;
    let sql = "INSERT INTO customer.device (account_id, fingerprint) VALUES ($1, $2) RETURNING id";
    let row = sqlx::query_scalar(sql).bind(id).bind(fingerprint(&text));
    Ok((row.fetch_one(db).await?, text))
}

/// After a sign-in. A known device forgets only its own, because the others can be of a stranger who guesses.
pub(crate) async fn forget_failures(
    db: &mut PgConnection,
    id: i64,
    device: Option<i64>,
) -> Result<(), CommandError> {
    if let Some(device) = device {
        let sql =
            "UPDATE customer.device SET failures = 0, failed_at = NULL, used_at = clock_timestamp()
             WHERE id = $1";
        sqlx::query(sql).bind(device).execute(db).await?;
        return Ok(());
    }
    let sql = "UPDATE customer.account SET failures = 0, failed_at = NULL
         WHERE id = $1 AND failures > 0";
    sqlx::query(sql).bind(id).execute(db).await?;
    Ok(())
}

/// Everything that could let a thief in ends: the sessions, the known devices, and what was sent by email.
pub(crate) async fn replace_password(
    db: &mut PgConnection,
    id: i64,
    password: &str,
) -> Result<(), CommandError> {
    set_password(&mut *db, id, password).await?;
    delete_resets(&mut *db, id).await?;
    close_email_changes(&mut *db, id).await?;
    end_sessions(db, id).await
}

pub(crate) async fn set_name(
    db: &mut PgConnection,
    id: i64,
    name: &str,
) -> Result<(), CommandError> {
    let sql = "UPDATE customer.account SET name = $2 WHERE id = $1";
    sqlx::query(sql).bind(id).bind(name).execute(db).await?;
    Ok(())
}

/// `false` if another account has the address.
pub(crate) async fn set_email(
    db: &mut PgConnection,
    id: i64,
    email: &str,
) -> Result<bool, CommandError> {
    // Somebody can register the address at this moment, so only the index knows.
    let mut try_it = db.begin().await?;
    let sql = "UPDATE customer.account SET email = $2 WHERE id = $1";
    let save = sqlx::query(sql).bind(id).bind(email);
    match save.execute(&mut *try_it).await {
        Ok(_) => {
            try_it.commit().await?;
            Ok(true)
        }
        Err(sqlx::Error::Database(error)) if error.constraint() == Some("account_email") => {
            try_it.rollback().await?;
            Ok(false)
        }
        Err(error) => Err(error.into()),
    }
}

/// How often this customer has asked in the last hour, and how often anybody has asked for this address.
pub(crate) async fn email_changes_of_last_hour(
    db: &mut PgConnection,
    account: i64,
    email: &str,
) -> Result<(i64, i64), CommandError> {
    let sql = "SELECT
         (SELECT count(*) FROM customer.email_change
             WHERE account_id = $1 AND asked_at > clock_timestamp() - interval '1 hour'),
         (SELECT count(*) FROM customer.email_change
             WHERE email = $2 AND asked_at > clock_timestamp() - interval '1 hour')";
    let row = sqlx::query_as(sql).bind(account).bind(email);
    Ok(row.fetch_one(db).await?)
}

/// Replaces an earlier one, so that a link to a wrong address does not work any more.
pub(crate) async fn add_email_change(
    db: &mut PgConnection,
    account: i64,
    channel: i64,
    email: &str,
    old_email: &str,
) -> Result<i64, CommandError> {
    close_email_changes(&mut *db, account).await?;
    let sql = "INSERT INTO customer.email_change (account_id, channel_id, email, old_email)
         VALUES ($1, $2, $3, $4) RETURNING id";
    let row = sqlx::query_scalar(sql).bind(account).bind(channel);
    Ok(row.bind(email).bind(old_email).fetch_one(db).await?)
}

/// No link that was sent before works any more.
pub(crate) async fn close_email_changes(
    db: &mut PgConnection,
    account: i64,
) -> Result<(), CommandError> {
    let sql = "UPDATE customer.email_change SET open = false, fingerprint = NULL, expires_at = NULL
         WHERE account_id = $1 AND open";
    sqlx::query(sql).bind(account).execute(db).await?;
    Ok(())
}

/// Never waits for somebody who holds one. The jobs try for a few hours only.
pub(crate) async fn delete_old_email_changes(db: &mut PgConnection) -> Result<(), CommandError> {
    let sql = "DELETE FROM customer.email_change WHERE id IN (
             SELECT id FROM customer.email_change WHERE asked_at < now() - interval '2 days'
             ORDER BY asked_at LIMIT $1 FOR UPDATE SKIP LOCKED)";
    sqlx::query(sql).bind(MOST_DELETED).execute(db).await?;
    Ok(())
}

/// Gives the new address and the channel. Nothing if it is not open any more, or if an account has the address.
pub(crate) async fn save_email_code(
    db: &mut PgConnection,
    change: i64,
    fingerprint: &[u8],
) -> Result<Option<(String, i64)>, CommandError> {
    let sql = "UPDATE customer.email_change c SET fingerprint = $2,
             expires_at = clock_timestamp() + interval '1 hour'
         WHERE id = $1 AND open AND NOT EXISTS (SELECT FROM customer.account a WHERE a.email = c.email)
         RETURNING email, channel_id";
    let row = sqlx::query_as(sql).bind(change).bind(fingerprint);
    Ok(row.fetch_optional(db).await?)
}

/// The old address and the channel.
pub(crate) async fn old_email(
    db: impl PgExecutor<'_>,
    change: i64,
) -> Result<Option<(String, i64)>, CommandError> {
    let sql = "SELECT old_email, channel_id FROM customer.email_change WHERE id = $1";
    Ok(sqlx::query_as(sql).bind(change).fetch_optional(db).await?)
}

/// The new address. Nothing for a code that is unknown, used, too old, or of another customer.
pub(crate) async fn email_of_code(
    db: &mut PgConnection,
    account: i64,
    fingerprint: &[u8],
) -> Result<Option<String>, CommandError> {
    let sql = "SELECT email FROM customer.email_change
         WHERE fingerprint = $1 AND account_id = $2 AND open AND expires_at > clock_timestamp()";
    let row = sqlx::query_scalar(sql).bind(fingerprint).bind(account);
    Ok(row.fetch_optional(db).await?)
}

/// The addresses that a customer has asked for, and when, in microseconds since 1970.
pub(crate) async fn email_changes(
    db: impl PgExecutor<'_>,
    account: i64,
) -> Result<Vec<(String, i64)>, CommandError> {
    let sql = "SELECT email, (extract(epoch FROM asked_at) * 1000000)::bigint
         FROM customer.email_change WHERE account_id = $1 ORDER BY id";
    Ok(sqlx::query_as(sql).bind(account).fetch_all(db).await?)
}

/// Forgets the known devices too.
async fn set_password(db: &mut PgConnection, id: i64, password: &str) -> Result<(), CommandError> {
    let sql = "UPDATE customer.account SET password = $2, failures = 0, failed_at = NULL
         WHERE id = $1";
    let save = sqlx::query(sql).bind(id).bind(password);
    save.execute(&mut *db).await?;
    let sql = "DELETE FROM customer.device WHERE account_id = $1";
    sqlx::query(sql).bind(id).execute(db).await?;
    Ok(())
}

pub(crate) async fn me(db: impl PgExecutor<'_>, id: i64) -> Result<Option<Me>, CommandError> {
    let sql = "SELECT id AS customer, name, email FROM customer.account WHERE id = $1";
    Ok(sqlx::query_as(sql).bind(id).fetch_optional(db).await?)
}

/// The name, the email address, and when it was added, in microseconds since 1970.
pub(crate) async fn account(
    db: impl PgExecutor<'_>,
    id: i64,
) -> Result<Option<(String, String, i64)>, CommandError> {
    let sql = "SELECT name, email, (extract(epoch FROM created_at) * 1000000)::bigint
         FROM customer.account WHERE id = $1";
    Ok(sqlx::query_as(sql).bind(id).fetch_optional(db).await?)
}

/// When the sessions end, and when the known devices were used, in microseconds since 1970.
pub(crate) async fn sign_ins(
    db: impl PgExecutor<'_>,
    id: i64,
) -> Result<(Vec<i64>, Vec<i64>), CommandError> {
    let sql = "SELECT
         ARRAY(SELECT (extract(epoch FROM expires_at) * 1000000)::bigint FROM customer.session
             WHERE customer_id = $1 AND expires_at > now() ORDER BY id),
         ARRAY(SELECT (extract(epoch FROM used_at) * 1000000)::bigint FROM customer.device
             WHERE account_id = $1 ORDER BY id)";
    Ok(sqlx::query_as(sql).bind(id).fetch_one(db).await?)
}

/// Waits until no command of this customer is running. A new one waits for the end of this command, and then has no session. It must
/// come before every other lock, because the commands that it waits for need those.
pub(crate) async fn wait_for_commands(
    db: &mut PgConnection,
    customer: i64,
) -> Result<(), CommandError> {
    let sql = "SELECT pg_advisory_xact_lock(hashtextextended('customer ' || $1::bigint, 0))";
    sqlx::query(sql).bind(customer).execute(db).await?;
    Ok(())
}

/// With everything of this module. Gives the IDs of the addresses. The command must hold the lock of the account.
pub(crate) async fn delete_account(
    db: &mut PgConnection,
    id: i64,
) -> Result<Vec<i64>, CommandError> {
    end_sessions(&mut *db, id).await?;
    delete_resets(&mut *db, id).await?;
    let sql = "DELETE FROM customer.device WHERE account_id = $1";
    sqlx::query(sql).bind(id).execute(&mut *db).await?;
    let sql = "DELETE FROM customer.email_change WHERE account_id = $1";
    sqlx::query(sql).bind(id).execute(&mut *db).await?;
    let sql = "DELETE FROM customer.address WHERE account_id = $1 RETURNING id";
    let addresses = sqlx::query_scalar(sql).bind(id).fetch_all(&mut *db).await?;
    let sql = "DELETE FROM customer.account WHERE id = $1";
    sqlx::query(sql).bind(id).execute(db).await?;
    Ok(addresses)
}

/// Never waits for somebody who holds one.
pub(crate) async fn delete_old_resets(db: &mut PgConnection) -> Result<(), CommandError> {
    let sql = "DELETE FROM customer.reset WHERE id IN (
             SELECT id FROM customer.reset WHERE asked_at < now() - interval '1 day'
             ORDER BY asked_at LIMIT $1 FOR UPDATE SKIP LOCKED)";
    sqlx::query(sql).bind(MOST_DELETED).execute(db).await?;
    Ok(())
}

pub(crate) async fn resets_of_last_hour(
    db: &mut PgConnection,
    account: i64,
) -> Result<i64, CommandError> {
    let sql = "SELECT count(*) FROM customer.reset
         WHERE account_id = $1 AND asked_at > clock_timestamp() - interval '1 hour'";
    Ok(sqlx::query_scalar(sql).bind(account).fetch_one(db).await?)
}

pub(crate) async fn add_reset(
    db: &mut PgConnection,
    account: i64,
    channel: i64,
) -> Result<i64, CommandError> {
    let sql = "INSERT INTO customer.reset (account_id, channel_id) VALUES ($1, $2) RETURNING id";
    let row = sqlx::query_scalar(sql).bind(account).bind(channel);
    Ok(row.fetch_one(db).await?)
}

/// Gives the address and the name of the customer, and the channel. Nothing if the reset is gone.
pub(crate) async fn save_code(
    db: &mut PgConnection,
    reset: i64,
    fingerprint: &[u8],
) -> Result<Option<((String, String), i64)>, CommandError> {
    let sql = "UPDATE customer.reset r SET fingerprint = $2,
             expires_at = clock_timestamp() + interval '1 hour'
         FROM customer.account a WHERE r.id = $1 AND a.id = r.account_id
         RETURNING a.email, a.name, r.channel_id";
    let row = sqlx::query_as(sql).bind(reset).bind(fingerprint);
    let found: Option<(String, String, i64)> = row.fetch_optional(db).await?;
    Ok(found.map(|(email, name, channel)| ((email, name), channel)))
}

/// Nothing for a code that is unknown, used or too old.
pub(crate) async fn account_of_code(
    db: impl PgExecutor<'_>,
    fingerprint: &[u8],
) -> Result<Option<i64>, CommandError> {
    let sql = "SELECT account_id FROM customer.reset
         WHERE fingerprint = $1 AND expires_at > clock_timestamp()";
    let row = sqlx::query_scalar(sql).bind(fingerprint);
    Ok(row.fetch_optional(db).await?)
}

pub(crate) async fn delete_resets(db: &mut PgConnection, account: i64) -> Result<(), CommandError> {
    let sql = "DELETE FROM customer.reset WHERE account_id = $1";
    sqlx::query(sql).bind(account).execute(db).await?;
    Ok(())
}

/// Gives nothing if the code is taken.
pub(crate) async fn add_group(
    db: &mut PgConnection,
    code: &str,
    name: &str,
) -> Result<Option<i64>, CommandError> {
    let sql = "INSERT INTO customer.customer_group (code, name) VALUES ($1, $2)
         ON CONFLICT ON CONSTRAINT customer_group_code DO NOTHING RETURNING id";
    let row = sqlx::query_scalar(sql).bind(code).bind(name);
    Ok(row.fetch_optional(db).await?)
}

/// Gives the version and the name. Until the end of the command, nobody can change it or put a customer in it.
pub(crate) async fn lock_group(
    db: &mut PgConnection,
    id: i64,
) -> Result<(Version, String), CommandError> {
    let sql = "SELECT version, name FROM customer.customer_group WHERE id = $1 FOR UPDATE";
    let found = sqlx::query_as(sql).bind(id).fetch_optional(db).await?;
    found.ok_or(CommandError::NotFound("customer group"))
}

pub(crate) async fn group_exists(db: impl PgExecutor<'_>, id: i64) -> Result<bool, CommandError> {
    let sql = "SELECT EXISTS (SELECT FROM customer.customer_group WHERE id = $1)";
    Ok(sqlx::query_scalar(sql).bind(id).fetch_one(db).await?)
}

/// Does it exist? If so, nobody can delete it until the end of the command.
pub(crate) async fn keep_group(db: &mut PgConnection, id: i64) -> Result<bool, CommandError> {
    let sql = "SELECT id FROM customer.customer_group WHERE id = $1 FOR KEY SHARE";
    let found: Option<i64> = sqlx::query_scalar(sql).bind(id).fetch_optional(db).await?;
    Ok(found.is_some())
}

pub(crate) async fn save_group(
    db: &mut PgConnection,
    id: i64,
    version: Version,
    name: &str,
) -> Result<(), CommandError> {
    let sql = "UPDATE customer.customer_group SET version = $2, name = $3 WHERE id = $1";
    let save = sqlx::query(sql).bind(id).bind(version).bind(name);
    save.execute(db).await?;
    Ok(())
}

pub(crate) async fn has_customers(db: &mut PgConnection, group: i64) -> Result<bool, CommandError> {
    let sql = "SELECT EXISTS (SELECT FROM customer.account WHERE group_id = $1)";
    Ok(sqlx::query_scalar(sql).bind(group).fetch_one(db).await?)
}

pub(crate) async fn delete_group(db: &mut PgConnection, id: i64) -> Result<(), CommandError> {
    let sql = "DELETE FROM customer.customer_group WHERE id = $1";
    sqlx::query(sql).bind(id).execute(db).await?;
    Ok(())
}

/// Gives the group of each customer that exists. Always in the same order, so that two commands do not block each other.
pub(crate) async fn lock_customers(
    db: &mut PgConnection,
    ids: &[i64],
) -> Result<Vec<(i64, i64)>, CommandError> {
    let sql = "SELECT id, group_id FROM customer.account WHERE id = ANY($1)
         ORDER BY id FOR NO KEY UPDATE";
    Ok(sqlx::query_as(sql).bind(ids).fetch_all(db).await?)
}

pub(crate) async fn set_group(
    db: &mut PgConnection,
    group: i64,
    customers: &[i64],
) -> Result<(), CommandError> {
    let sql = "UPDATE customer.account SET group_id = $1 WHERE id = ANY($2)";
    let save = sqlx::query(sql).bind(group).bind(customers);
    save.execute(db).await?;
    Ok(())
}

pub(crate) async fn group_of(
    db: impl PgExecutor<'_>,
    customer: i64,
) -> Result<Option<i64>, CommandError> {
    let sql = "SELECT group_id FROM customer.account WHERE id = $1";
    let row = sqlx::query_scalar(sql).bind(customer);
    Ok(row.fetch_optional(db).await?)
}

pub(crate) async fn groups(
    db: impl PgExecutor<'_>,
    after: Option<i64>,
    limit: i64,
) -> Result<Vec<ListedGroup>, CommandError> {
    let sql = "SELECT id, version, code, name FROM customer.customer_group
         WHERE id > coalesce($1::bigint, 0) ORDER BY id LIMIT $2";
    let list = sqlx::query_as(sql).bind(after).bind(limit);
    Ok(list.fetch_all(db).await?)
}

pub(crate) async fn customer(
    db: impl PgExecutor<'_>,
    id: i64,
) -> Result<Option<ListedCustomer>, CommandError> {
    let sql = "SELECT id, email, name, group_id, (extract(epoch FROM created_at) * 1000000)::bigint AS created
         FROM customer.account WHERE id = $1";
    Ok(sqlx::query_as(sql).bind(id).fetch_optional(db).await?)
}

pub(crate) async fn customers(
    db: impl PgExecutor<'_>,
    (email, group): (Option<&str>, Option<i64>),
    after: Option<i64>,
    limit: i64,
) -> Result<Vec<ListedCustomer>, CommandError> {
    // Separate conditions, so that PostgreSQL makes a new plan for each search and uses the index that fits.
    let mut query = QueryBuilder::new(
        "SELECT id, email, name, group_id, (extract(epoch FROM created_at) * 1000000)::bigint AS created
         FROM customer.account WHERE id > ",
    );
    query.push_bind(after.unwrap_or(0));
    if let Some(email) = email {
        query.push(" AND email = ").push_bind(email);
    }
    if let Some(group) = group {
        query.push(" AND group_id = ").push_bind(group);
    }
    query.push(" ORDER BY id LIMIT ").push_bind(limit);
    Ok(query.build_query_as().fetch_all(db).await?)
}

#[derive(sqlx::FromRow)]
pub(crate) struct SavedAddress {
    pub(crate) id: i64,
    pub(crate) version: Version,
    pub(crate) usual: bool,
    #[sqlx(flatten)]
    pub(crate) address: Address,
}

/// All addresses of a customer. Nobody else can change them until the end of the command.
pub(crate) async fn lock_addresses(
    db: &mut PgConnection,
    account: i64,
) -> Result<Vec<SavedAddress>, CommandError> {
    let sql = "SELECT id FROM customer.account WHERE id = $1 FOR NO KEY UPDATE";
    let found: Option<i64> = sqlx::query_scalar(sql)
        .bind(account)
        .fetch_optional(&mut *db)
        .await?;
    found.ok_or(CommandError::NotFound("customer"))?;
    addresses(db, account).await
}

/// The usual one first.
pub(crate) async fn addresses(
    db: impl PgExecutor<'_>,
    account: i64,
) -> Result<Vec<SavedAddress>, CommandError> {
    let sql =
        "SELECT id, version, usual, name, company, street, city, region, postcode, country, phone
         FROM customer.address WHERE account_id = $1 ORDER BY usual DESC, id";
    Ok(sqlx::query_as(sql).bind(account).fetch_all(db).await?)
}

pub(crate) async fn add_address(
    db: &mut PgConnection,
    account: i64,
    new: &Address,
    usual: bool,
) -> Result<i64, CommandError> {
    let sql = "INSERT INTO customer.address
             (account_id, usual, name, company, street, city, region, postcode, country, phone)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10) RETURNING id";
    let row = sqlx::query_scalar(sql).bind(account).bind(usual);
    let row = row.bind(&new.name).bind(&new.company).bind(&new.street);
    let row = row.bind(&new.city).bind(&new.region).bind(&new.postcode);
    let row = row.bind(&new.country).bind(&new.phone);
    Ok(row.fetch_one(db).await?)
}

pub(crate) async fn save_address(
    db: &mut PgConnection,
    id: i64,
    version: Version,
    new: &Address,
) -> Result<(), CommandError> {
    let sql = "UPDATE customer.address SET version = $2, name = $3, company = $4, street = $5,
             city = $6, region = $7, postcode = $8, country = $9, phone = $10
         WHERE id = $1";
    let row = sqlx::query(sql).bind(id).bind(version);
    let row = row.bind(&new.name).bind(&new.company).bind(&new.street);
    let row = row.bind(&new.city).bind(&new.region).bind(&new.postcode);
    row.bind(&new.country).bind(&new.phone).execute(db).await?;
    Ok(())
}

/// Does not change the version, because the address stays the same.
pub(crate) async fn set_usual(
    db: &mut PgConnection,
    id: i64,
    usual: bool,
) -> Result<(), CommandError> {
    let sql = "UPDATE customer.address SET usual = $2 WHERE id = $1";
    sqlx::query(sql).bind(id).bind(usual).execute(db).await?;
    Ok(())
}

pub(crate) async fn delete_address(db: &mut PgConnection, id: i64) -> Result<(), CommandError> {
    let sql = "DELETE FROM customer.address WHERE id = $1";
    sqlx::query(sql).bind(id).execute(db).await?;
    Ok(())
}

pub(crate) async fn account_exists(db: impl PgExecutor<'_>, id: i64) -> Result<bool, CommandError> {
    let sql = "SELECT EXISTS (SELECT FROM customer.account WHERE id = $1)";
    Ok(sqlx::query_scalar(sql).bind(id).fetch_one(db).await?)
}

/// Never waits for somebody who holds one.
pub(crate) async fn delete_old_sessions(db: &mut PgConnection) -> Result<(), CommandError> {
    let sql = "DELETE FROM customer.session WHERE id IN (
             SELECT id FROM customer.session WHERE expires_at < now()
             ORDER BY expires_at LIMIT $1 FOR UPDATE SKIP LOCKED)";
    sqlx::query(sql).bind(MOST_DELETED).execute(db).await?;
    Ok(())
}

pub(crate) async fn add_session(
    db: &mut PgConnection,
    customer: i64,
    fingerprint: &[u8],
    keep: Duration,
) -> Result<(), CommandError> {
    let sql = "INSERT INTO customer.session (customer_id, fingerprint, expires_at)
         VALUES ($1, $2, now() + make_interval(secs => $3))";
    let row = sqlx::query(sql).bind(customer).bind(fingerprint);
    row.bind(keep.as_secs_f64()).execute(db).await?;
    Ok(())
}

pub(crate) async fn session_owner(
    db: impl PgExecutor<'_>,
    fingerprint: &[u8],
) -> Result<Option<SessionOwner>, CommandError> {
    let sql = "SELECT customer_id, id FROM customer.session
         WHERE fingerprint = $1 AND expires_at > statement_timestamp()";
    let row = sqlx::query_as(sql).bind(fingerprint);
    let found: Option<(i64, i64)> = row.fetch_optional(db).await?;
    Ok(found.map(|(customer, session)| SessionOwner { customer, session }))
}

pub(crate) async fn is_open(
    db: &mut PgConnection,
    owner: SessionOwner,
) -> Result<bool, CommandError> {
    // Until the end of the command, nobody can delete the account, see `wait_for_commands`. Commands do not wait for each other. It is a
    // statement of its own, so that the next one sees what happened while this one waited.
    let sql = "SELECT pg_advisory_xact_lock_shared(hashtextextended('customer ' || $1::bigint, 0))";
    sqlx::query(sql)
        .bind(owner.customer)
        .execute(&mut *db)
        .await?;
    let sql = "SELECT EXISTS (SELECT FROM customer.session
         WHERE id = $1 AND customer_id = $2 AND expires_at > statement_timestamp())";
    let row = sqlx::query_scalar(sql).bind(owner.session);
    Ok(row.bind(owner.customer).fetch_one(db).await?)
}

pub(crate) async fn end_session(db: &mut PgConnection, id: i64) -> Result<(), CommandError> {
    let sql = "DELETE FROM customer.session WHERE id = $1";
    sqlx::query(sql).bind(id).execute(db).await?;
    Ok(())
}

/// Signs a customer out on every device. It counts for every request that starts after the command.
pub(crate) async fn end_sessions(db: &mut PgConnection, customer: i64) -> Result<(), CommandError> {
    let sql = "DELETE FROM customer.session WHERE customer_id = $1";
    sqlx::query(sql).bind(customer).execute(db).await?;
    Ok(())
}
