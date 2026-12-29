//! The only place with SQL.

use ecomminux_kernel::command::{CommandError, Tx};
use ecomminux_kernel::secret::fingerprint;
use sqlx::PgExecutor;
use sqlx::postgres::PgConnection;

use crate::code::{clean, current_step, is_from_app, step_of};

/// The kind in the change log. The ID is the one of the staff member.
pub(crate) const PHONE: &str = "second_step.phone";

/// Not `Debug`, although both secrets are encrypted.
#[derive(sqlx::FromRow)]
pub(crate) struct Phone {
    secret: Option<Vec<u8>>,
    last_step: i64,
    /// Only while it can still be finished.
    new_secret: Option<Vec<u8>>,
}

impl Phone {
    pub(crate) fn is_active(&self) -> bool {
        self.secret.is_some()
    }
}

fn purpose(staff: i64) -> String {
    format!("second_step.phone:{staff}")
}

/// Until the end of the command, nobody else can use a code or change the phone.
pub(crate) async fn lock(db: &mut PgConnection, staff: i64) -> Result<Phone, CommandError> {
    let sql = "INSERT INTO second_step.phone (staff_id) VALUES ($1) ON CONFLICT DO NOTHING";
    sqlx::query(sql).bind(staff).execute(&mut *db).await?;
    let sql = "SELECT secret, last_step,
             CASE WHEN new_until > clock_timestamp() THEN new_secret END AS new_secret
         FROM second_step.phone WHERE staff_id = $1 FOR UPDATE";
    Ok(sqlx::query_as(sql).bind(staff).fetch_one(db).await?)
}

/// Whether a phone counts, and how many spare codes are left.
pub(crate) async fn state(
    db: impl PgExecutor<'_>,
    staff: i64,
) -> Result<(bool, i32), CommandError> {
    let sql =
        "SELECT EXISTS (SELECT FROM second_step.phone WHERE staff_id = $1 AND secret IS NOT NULL),
             (SELECT count(*)::int FROM second_step.spare_code WHERE staff_id = $1 AND NOT is_new)";
    Ok(sqlx::query_as(sql).bind(staff).fetch_one(db).await?)
}

/// Is it a right code of the phone that counts, or a spare one? Then it is used up. Needs the lock.
pub(crate) async fn use_code(
    tx: &mut Tx,
    staff: i64,
    phone: &Phone,
    answer: &str,
) -> Result<bool, CommandError> {
    let Some(secret) = &phone.secret else {
        return Ok(false);
    };
    let answer = clean(answer);
    if !is_from_app(&answer) {
        let sql = "DELETE FROM second_step.spare_code
             WHERE staff_id = $1 AND fingerprint = $2 AND NOT is_new";
        let used = sqlx::query(sql).bind(staff).bind(fingerprint(&answer));
        let is_right = used.execute(tx.db()).await?.rows_affected() > 0;
        if is_right {
            tx.record(PHONE, staff, "spare_code_used");
        }
        return Ok(is_right);
    }
    let secret = tx.encryption().decrypt(&purpose(staff), secret)?;
    let step = step_of(&secret, &answer, current_step()?, phone.last_step);
    let Some(step) = step else {
        return Ok(false);
    };
    let sql = "UPDATE second_step.phone SET last_step = $2 WHERE staff_id = $1";
    let save = sqlx::query(sql).bind(staff).bind(step);
    save.execute(tx.db()).await?;
    Ok(true)
}

/// Saves a phone that waits for its first code, and forgets another one that waits. Needs the lock.
pub(crate) async fn begin(
    tx: &mut Tx,
    staff: i64,
    secret: &str,
    spares: &[String],
) -> Result<(), CommandError> {
    let sealed = tx.encryption().encrypt(&purpose(staff), secret)?;
    let sql = "UPDATE second_step.phone SET new_secret = $2,
             new_until = clock_timestamp() + interval '10 minutes' WHERE staff_id = $1";
    let save = sqlx::query(sql).bind(staff).bind(sealed);
    save.execute(tx.db()).await?;
    let sql = "DELETE FROM second_step.spare_code WHERE staff_id = $1 AND is_new";
    sqlx::query(sql).bind(staff).execute(tx.db()).await?;
    let spares: Vec<_> = spares.iter().map(|one| fingerprint(&clean(one))).collect();
    let sql = "INSERT INTO second_step.spare_code (staff_id, fingerprint, is_new)
         SELECT $1, one, true FROM unnest($2::bytea[]) one";
    let save = sqlx::query(sql).bind(staff).bind(spares);
    save.execute(tx.db()).await?;
    Ok(())
}

/// With the first right code of the phone that waits, it counts, and the one before does not any more. Needs the lock.
pub(crate) async fn finish(
    tx: &mut Tx,
    staff: i64,
    phone: &Phone,
    answer: &str,
) -> Result<bool, CommandError> {
    let Some(sealed) = &phone.new_secret else {
        return Ok(false);
    };
    let secret = tx.encryption().decrypt(&purpose(staff), sealed)?;
    let Some(step) = step_of(&secret, &clean(answer), current_step()?, 0) else {
        return Ok(false);
    };
    let sql = "DELETE FROM second_step.spare_code WHERE staff_id = $1 AND NOT is_new";
    sqlx::query(sql).bind(staff).execute(tx.db()).await?;
    let sql = "UPDATE second_step.spare_code SET is_new = false WHERE staff_id = $1";
    sqlx::query(sql).bind(staff).execute(tx.db()).await?;
    let sql = "UPDATE second_step.phone SET secret = new_secret, last_step = $2,
             new_secret = NULL, new_until = NULL WHERE staff_id = $1";
    let save = sqlx::query(sql).bind(staff).bind(step);
    save.execute(tx.db()).await?;
    tx.record(PHONE, staff, "added");
    Ok(true)
}

/// Also one that waits.
pub(crate) async fn remove(tx: &mut Tx, staff: i64) -> Result<(), CommandError> {
    let sql = "DELETE FROM second_step.spare_code WHERE staff_id = $1";
    sqlx::query(sql).bind(staff).execute(tx.db()).await?;
    let sql = "UPDATE second_step.phone SET secret = NULL, new_secret = NULL, new_until = NULL
         WHERE staff_id = $1";
    sqlx::query(sql).bind(staff).execute(tx.db()).await?;
    tx.record(PHONE, staff, "removed");
    Ok(())
}

/// Encrypts with the first key what has another one. Gives how many phones that were.
pub(crate) async fn encrypt_again(tx: &mut Tx) -> Result<u32, CommandError> {
    let sql = "SELECT staff_id, secret, new_secret FROM second_step.phone
         WHERE secret IS NOT NULL OR new_secret IS NOT NULL ORDER BY staff_id FOR UPDATE";
    type Row = (i64, Option<Vec<u8>>, Option<Vec<u8>>);
    let rows: Vec<Row> = sqlx::query_as(sql).fetch_all(tx.db()).await?;
    let mut count = 0;
    for (staff, secret, new_secret) in rows {
        let keys = tx.encryption();
        let again = |sealed: Option<Vec<u8>>| match sealed {
            Some(sealed) if !keys.is_newest(&sealed) => {
                let secret = keys.decrypt(&purpose(staff), &sealed)?;
                keys.encrypt(&purpose(staff), &secret)
                    .map(|new| (Some(new), true))
            }
            same => Ok((same, false)),
        };
        let (secret, new_secret) = (again(secret)?, again(new_secret)?);
        if !secret.1 && !new_secret.1 {
            continue;
        }
        let sql = "UPDATE second_step.phone SET secret = $2, new_secret = $3 WHERE staff_id = $1";
        let save = sqlx::query(sql).bind(staff).bind(secret.0);
        save.bind(new_secret.0).execute(tx.db()).await?;
        tx.record(PHONE, staff, "encrypted_again");
        count += 1;
    }
    Ok(count)
}
