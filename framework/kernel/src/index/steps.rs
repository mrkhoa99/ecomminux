//! The work of an index, step by step: some changes, then some records that wait or belong to a rebuild,
//! and again. One worker does it alone, so no write can overtake another one.

use std::collections::HashSet;
use std::time::{Duration, Instant};

use sqlx::postgres::PgConnection;
use sqlx::{AssertSqlSafe, Connection};

use super::{IndexKind, Slot};
use crate::access::{Access, Caller, MAINTAIN};
use crate::change::{Reader, ReaderError};
use crate::command::{Command, CommandError, Database, Tx};

const CHANGES_AT_ONCE: u32 = 500;
const RECORDS_AT_ONCE: usize = 500;

/// While somebody else needs a table for long, such as a backup, edits go on.
const TRY_LOCK_EVERY: Duration = Duration::from_secs(5);

const LOST: CommandError = CommandError::Conflict("another worker has this index now");

/// Proves that a worker still has the index.
#[derive(Clone, Copy, Debug)]
pub(super) struct Guard {
    name: &'static str,
    worker: i64,
}

impl Guard {
    fn caller(self) -> Caller {
        Caller::system(self.name)
    }

    /// Must be the first step of every write. A worker that takes the index then waits for the end of
    /// this transaction.
    async fn check(self, db: &mut PgConnection) -> Result<(), CommandError> {
        let sql = "SELECT FROM kernel.index_state WHERE name = $1 AND worker = $2 FOR UPDATE";
        let found = sqlx::query(sql).bind(self.name).bind(self.worker);
        found.fetch_optional(db).await?.map(|_| ()).ok_or(LOST)
    }
}

/// What a write means for the rebuild.
#[derive(Clone, Copy, Debug)]
pub(super) enum Written {
    Changes,
    /// These records do not wait any more.
    Waiting,
    /// This many records of the rebuild. The last one has this ID.
    Rebuild {
        records: i64,
        last: i64,
    },
}

/// The commands of the module, with everything that belongs into the same transaction.
struct Write<'a, C> {
    guard: Guard,
    commands: Vec<C>,
    records: &'a [i64],
    written: Written,
}

impl<C: Command> Command for Write<'_, C> {
    const NAME: &'static str = C::NAME;
    const ACCESS: Access = C::ACCESS;
    const LIMIT: Duration = C::LIMIT;
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        self.guard.check(tx.db()).await?;
        for command in &self.commands {
            tx.run(command).await?;
        }
        let name = self.guard.name;
        let note = match self.written {
            Written::Changes => return Ok(()),
            Written::Waiting => {
                let sql = "DELETE FROM kernel.index_record WHERE name = $1 AND record_id = ANY ($2)";
                sqlx::query(sql).bind(name).bind(self.records)
            }
            Written::Rebuild { records, last } => sqlx::query(
                "UPDATE kernel.index_state SET after_id = $2, written = written + $3 WHERE name = $1",
            )
            .bind(name)
            .bind(last)
            .bind(records),
        };
        note.execute(tx.db()).await?;
        Ok(())
    }
}

pub(super) async fn write<C: Command>(
    database: &Database,
    guard: Guard,
    commands: Vec<C>,
    records: &[i64],
    written: Written,
) -> Result<(), CommandError> {
    let write = Write {
        guard,
        commands,
        records,
        written,
    };
    database.execute(&guard.caller(), &write).await
}

/// Puts records on the list, to be written later.
struct Wait<'a> {
    guard: Guard,
    records: &'a [i64],
}

impl Command for Wait<'_> {
    const NAME: &'static str = "kernel.wait_for_index";
    const ACCESS: Access = Access::Needs(&MAINTAIN);
    /// There can be millions.
    const LIMIT: Duration = Duration::from_secs(60);
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        tx.nothing_to_record();
        self.guard.check(tx.db()).await?;
        sqlx::query(
            "INSERT INTO kernel.index_record (name, record_id) SELECT $1, unnest($2::bigint[])
             ON CONFLICT DO NOTHING",
        )
        .bind(self.guard.name)
        .bind(self.records)
        .execute(tx.db())
        .await?;
        Ok(())
    }
}

/// Locks tables until the end of the transaction, or returns `false` if somebody else needs one of them
/// for long.
async fn lock(db: &mut PgConnection, tables: &[&str], mode: &str) -> Result<bool, CommandError> {
    if tables.is_empty() {
        return Ok(true);
    }
    // While it waits, new readers can wait behind it, also those of the other place. So it is short.
    // Trying without any wait would never succeed in a busy shop.
    sqlx::query("SET LOCAL lock_timeout = '200ms'")
        .execute(&mut *db)
        .await?;
    // After an error, only this inner part is undone.
    let mut inner = db.begin().await?;
    let sql = format!("LOCK TABLE {} IN {mode} MODE", tables.join(", "));
    let locked = sqlx::raw_sql(AssertSqlSafe(sql)).execute(&mut *inner).await;
    match locked {
        Ok(_) => {
            inner.commit().await?;
            Ok(true)
        }
        Err(sqlx::Error::Database(error)) if error.code().as_deref() == Some("55P03") => {
            inner.rollback().await?;
            Ok(false)
        }
        Err(error) => Err(error.into()),
    }
}

/// Empties a place, and notes that it is being filled. `false` if somebody still needs it.
struct Begin<C> {
    guard: Guard,
    empty: C,
    tables: &'static [&'static str],
    slot: Slot,
    version: i32,
}

impl<C: Command> Command for Begin<C> {
    const NAME: &'static str = C::NAME;
    const ACCESS: Access = C::ACCESS;
    const LIMIT: Duration = C::LIMIT;
    type Output = bool;

    async fn run(&self, tx: &mut Tx) -> Result<bool, CommandError> {
        self.guard.check(tx.db()).await?;
        if !lock(tx.db(), self.tables, "ACCESS EXCLUSIVE").await? {
            tx.nothing_to_record();
            return Ok(false);
        }
        tx.run(&self.empty).await?;
        sqlx::query(
            "UPDATE kernel.index_state SET building = $2, building_version = $3, began_at = now(),
                 after_id = 0, written = 0, wanted = false
             WHERE name = $1",
        )
        .bind(self.guard.name)
        .bind(self.slot.number)
        .bind(self.version)
        .execute(tx.db())
        .await?;
        Ok(true)
    }
}

pub(super) async fn begin<C: Command>(
    database: &Database,
    guard: Guard,
    empty: C,
    tables: &'static [&'static str],
    slot: Slot,
    version: i32,
) -> Result<bool, CommandError> {
    let begin = Begin {
        guard,
        empty,
        tables,
        slot,
        version,
    };
    database.execute(&guard.caller(), &begin).await
}

/// Gives up a rebuild that has missed changes, and asks for a new one.
struct StartAgainLater(Guard);

impl Command for StartAgainLater {
    const NAME: &'static str = "kernel.start_index_later";
    const ACCESS: Access = Access::Needs(&MAINTAIN);
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        tx.nothing_to_record();
        self.0.check(tx.db()).await?;
        sqlx::query(
            "UPDATE kernel.index_state SET building = NULL, building_version = NULL,
                 began_at = NULL, wanted = true
             WHERE name = $1",
        )
        .bind(self.0.name)
        .execute(tx.db())
        .await?;
        Ok(())
    }
}

/// Readers use the new place from now on. `false` if somebody needs its tables for long.
struct Switch {
    guard: Guard,
    tables: &'static [&'static str],
}

impl Command for Switch {
    const NAME: &'static str = "kernel.switch_index";
    const ACCESS: Access = Access::Needs(&MAINTAIN);
    const LIMIT: Duration = Duration::from_secs(60);
    type Output = bool;

    async fn run(&self, tx: &mut Tx) -> Result<bool, CommandError> {
        self.guard.check(tx.db()).await?;
        // The clean-up of PostgreSQL holds the same lock.
        if !lock(tx.db(), self.tables, "SHARE UPDATE EXCLUSIVE").await? {
            tx.nothing_to_record();
            return Ok(false);
        }
        // PostgreSQL would do it by itself, but only a minute later. Until then, it could read the whole
        // table for each request. It takes a sample, so this is fast for large tables too.
        for table in self.tables {
            sqlx::raw_sql(AssertSqlSafe(format!("ANALYZE {table}")))
                .execute(tx.db())
                .await?;
        }
        let id: i64 = sqlx::query_scalar(
            "UPDATE kernel.index_state SET slot = building, version = building_version,
                 switched_at = clock_timestamp(), building = NULL, building_version = NULL,
                 began_at = NULL
             WHERE name = $1 RETURNING id",
        )
        .bind(self.guard.name)
        .fetch_one(tx.db())
        .await?;
        tx.record("kernel.index", id, "switched");
        tx.clear(self.guard.name);
        Ok(true)
    }
}

/// Gives the index to this worker, and takes it from the one before.
struct Take {
    name: &'static str,
}

impl Command for Take {
    const NAME: &'static str = "kernel.take_index";
    const ACCESS: Access = Access::Needs(&MAINTAIN);
    type Output = i64;

    async fn run(&self, tx: &mut Tx) -> Result<i64, CommandError> {
        tx.nothing_to_record();
        let worker = sqlx::query_scalar(
            "INSERT INTO kernel.index_state AS i (name) VALUES ($1)
             ON CONFLICT (name) DO UPDATE SET worker = i.worker + 1 RETURNING worker",
        )
        .bind(self.name)
        .fetch_one(tx.db())
        .await?;
        Ok(worker)
    }
}

#[derive(Debug, sqlx::FromRow)]
struct State {
    slot: Option<i16>,
    version: Option<i32>,
    building: Option<i16>,
    building_version: Option<i32>,
    after_id: i64,
    wanted: bool,
    /// Since the last change of the place, in seconds.
    age: Option<f64>,
}

async fn load(database: &Database, name: &str) -> Result<Option<State>, CommandError> {
    let state = sqlx::query_as(
        "SELECT slot, version, building, building_version, after_id, wanted,
             extract(epoch FROM clock_timestamp() - switched_at)::float8 AS age
         FROM kernel.index_state WHERE name = $1",
    )
    .bind(name)
    .fetch_optional(database.read())
    .await?;
    Ok(state)
}

/// The answer to a worker that wants to do the work of an index.
#[derive(Debug)]
pub enum Taken {
    Yes(Box<Indexer>),
    /// Another worker does it.
    Busy,
    /// A newer program has built it, so this one must not change it.
    Newer,
}

/// Does the work of one index, for as long as no other worker takes it.
#[derive(Debug)]
pub struct Indexer {
    kind: IndexKind,
    database: Database,
    reader: Reader,
    guard: Guard,
    /// Somebody else needed a table for long, so it does not try before this.
    try_lock_at: Option<Instant>,
}

impl IndexKind {
    /// Takes the index, if no other worker has it.
    pub async fn take(&self, database: &Database) -> Result<Taken, ReaderError> {
        // Before the reader, because its kinds may be others in this version.
        if let Some(state) = load(database, self.name).await? {
            // An operator may have let an older program build it.
            let latest = state.building_version.or(state.version);
            if latest > Some(self.version) && !state.wanted {
                return Ok(Taken::Newer);
            }
        }
        let Some(reader) = database.reader(self.name, self.kinds).await? else {
            return Ok(Taken::Busy);
        };
        let take = Take { name: self.name };
        let worker = database.execute(&Caller::system(self.name), &take).await?;
        Ok(Taken::Yes(Box::new(Indexer {
            kind: *self,
            database: database.clone(),
            reader,
            guard: Guard {
                name: self.name,
                worker,
            },
            try_lock_at: None,
        })))
    }
}

impl Indexer {
    /// Does the next part of the work. `false` means that there is nothing to do now.
    pub async fn step(&mut self) -> Result<bool, ReaderError> {
        let batch = match self.reader.next(CHANGES_AT_ONCE).await {
            Err(ReaderError::MustRebuild) => {
                // From here on, the reader has all changes. The rebuild comes in the next steps, so that
                // both places get them.
                self.reader.begin_rebuild().await?;
                let state = self.state().await?;
                if !self.may_begin(&state) || !self.begin().await? {
                    let later = StartAgainLater(self.guard);
                    self.database.execute(&self.guard.caller(), &later).await?;
                }
                self.reader.finish_rebuild().await?;
                return Ok(true);
            }
            batch => batch?,
        };
        let state = self.state().await?;
        let read = state.slot.map(Slot::read);
        let filled = state.building.map(Slot::filled);
        let slots: Vec<_> = read.into_iter().chain(filled).collect();
        if !batch.is_empty() {
            let mut records = (self.kind.affected)(&self.database, batch.changes()).await?;
            // The first ones are the most important.
            let mut seen = HashSet::new();
            records.retain(|record| seen.insert(*record));
            let now = records.len().min(RECORDS_AT_ONCE);
            let (now, later) = records.split_at(now);
            // Without a place, the first build comes later and has them anyway.
            if !slots.is_empty() && !now.is_empty() {
                self.write(&slots, now, Written::Changes).await?;
            }
            if !slots.is_empty() && !later.is_empty() {
                let wait = Wait {
                    guard: self.guard,
                    records: later,
                };
                self.database.execute(&self.guard.caller(), &wait).await?;
            }
            // After a crash before this, the same changes come again, and are written again.
            self.reader.finish(&batch).await?;
        }
        let has_written = self.write_waiting(&slots).await?;
        if let Some(building) = state.building
            && state.building_version == Some(self.kind.version)
        {
            let has_built =
                self.may_lock() && self.build(Slot::filled(building), state.after_id).await?;
            return Ok(has_built || has_written || !batch.is_empty());
        }
        // `None` if it was never complete.
        let is_old = state.version < Some(self.kind.version);
        if (is_old || state.wanted || state.building.is_some())
            && self.may_begin(&state)
            && self.may_lock()
            && self.begin().await?
        {
            return Ok(true);
        }
        Ok(!batch.is_empty() || has_written)
    }

    /// Writes some of the records that wait. Were there any?
    async fn write_waiting(&self, slots: &[Slot]) -> Result<bool, CommandError> {
        let sql = "SELECT record_id FROM kernel.index_record WHERE name = $1
             ORDER BY record_id LIMIT $2";
        let records: Vec<i64> = sqlx::query_scalar(sql)
            .bind(self.kind.name)
            .bind(i64::try_from(RECORDS_AT_ONCE).unwrap_or(i64::MAX))
            .fetch_all(self.database.read())
            .await?;
        if records.is_empty() {
            return Ok(false);
        }
        self.write(slots, &records, Written::Waiting).await?;
        Ok(true)
    }

    /// Not while somebody can still read the place that was left last.
    fn may_begin(&self, state: &State) -> bool {
        let keep = self.kind.keep_old.as_secs_f64();
        state.age.is_none_or(|age| age >= keep)
    }

    fn may_lock(&self) -> bool {
        self.try_lock_at.is_none_or(|at| Instant::now() >= at)
    }

    /// Notes whether a table was locked, and returns the same.
    fn note_lock(&mut self, locked: bool) -> bool {
        self.try_lock_at = (!locked).then(|| Instant::now() + TRY_LOCK_EVERY);
        if !locked {
            tracing::info!(
                index = self.kind.name,
                "a table is in use, so the rebuild goes on later"
            );
        }
        locked
    }

    async fn state(&self) -> Result<State, CommandError> {
        let state = load(&self.database, self.kind.name).await?;
        state.ok_or(LOST)
    }

    async fn write(
        &self,
        slots: &[Slot],
        records: &[i64],
        written: Written,
    ) -> Result<(), CommandError> {
        (self.kind.write)(&self.database, self.guard, slots, records, written).await
    }

    /// Begins to fill the place that nobody reads. `false` if it must wait.
    async fn begin(&mut self) -> Result<bool, CommandError> {
        let slot = self.state().await?.slot;
        let slot = Slot::filled(slot.map_or(0, |slot| 1 - slot));
        let version = self.kind.version;
        let has_begun = (self.kind.empty)(&self.database, self.guard, slot, version).await?;
        if has_begun {
            tracing::info!(index = self.kind.name, version, "builds everything");
        }
        Ok(self.note_lock(has_begun))
    }

    /// Writes the next records of the rebuild, or ends it. `false` if it must wait.
    async fn build(&mut self, slot: Slot, after: i64) -> Result<bool, CommandError> {
        let limit = i64::try_from(RECORDS_AT_ONCE).unwrap_or(i64::MAX);
        let records = (self.kind.records)(&self.database, after, limit).await?;
        let Some(last) = records.last() else {
            return self.switch(slot).await;
        };
        // Otherwise, it would never end, or pass over some.
        let is_in_order = records.windows(2).all(|pair| pair[0] < pair[1]);
        if records[0] <= after || !is_in_order {
            let text = format!(
                "the index {}: the records are not in the order of their IDs",
                self.kind.name
            );
            return Err(CommandError::internal(text));
        }
        let written = Written::Rebuild {
            records: i64::try_from(records.len()).unwrap_or(i64::MAX),
            last: *last,
        };
        self.write(&[slot], &records, written).await?;
        // Later records come with the changes. Waiting for an empty list could take for ever, because
        // somebody may add records all the time.
        if records.len() < RECORDS_AT_ONCE {
            return self.switch(slot).await;
        }
        Ok(true)
    }

    async fn switch(&mut self, slot: Slot) -> Result<bool, CommandError> {
        let switch = Switch {
            guard: self.guard,
            tables: (self.kind.tables)(slot),
        };
        let has_switched = self.database.execute(&self.guard.caller(), &switch).await?;
        if has_switched {
            tracing::info!(index = self.kind.name, "is complete");
        }
        Ok(self.note_lock(has_switched))
    }
}
