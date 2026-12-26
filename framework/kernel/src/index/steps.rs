//! The work of an index, step by step: some changes, then some records of a rebuild, and again. One worker
//! does it alone, so no write can overtake another one.

use std::time::Duration;

use sqlx::postgres::PgConnection;

use super::look::Want;
use super::{IndexKind, Slot};
use crate::access::{Access, Caller, MAINTAIN};
use crate::change::{Reader, ReaderError};
use crate::command::{Command, CommandError, Database, Tx};

const CHANGES_AT_ONCE: u32 = 500;
const RECORDS_AT_ONCE: usize = 500;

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
    /// This many records of the rebuild. The last one has this ID.
    Rebuild {
        records: i64,
        last: i64,
    },
}

/// The commands of the module, with everything that belongs into the same transaction.
struct Write<C> {
    guard: Guard,
    commands: Vec<C>,
    written: Written,
}

impl<C: Command> Command for Write<C> {
    const NAME: &'static str = C::NAME;
    const ACCESS: Access = C::ACCESS;
    const LIMIT: Duration = C::LIMIT;
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        self.guard.check(tx.db()).await?;
        for command in &self.commands {
            tx.run(command).await?;
        }
        if let Written::Rebuild { records, last } = self.written {
            sqlx::query(
                "UPDATE kernel.index_state SET after_id = $2, written = written + $3 WHERE name = $1",
            )
            .bind(self.guard.name)
            .bind(last)
            .bind(records)
            .execute(tx.db())
            .await?;
        }
        Ok(())
    }
}

pub(super) async fn write<C: Command>(
    database: &Database,
    guard: Guard,
    commands: Vec<C>,
    written: Written,
) -> Result<(), CommandError> {
    let write = Write {
        guard,
        commands,
        written,
    };
    database.execute(&guard.caller(), &write).await
}

/// Empties a place, and notes that it is being filled.
struct Begin<C> {
    guard: Guard,
    empty: C,
    slot: Slot,
    version: i32,
}

impl<C: Command> Command for Begin<C> {
    const NAME: &'static str = C::NAME;
    const ACCESS: Access = C::ACCESS;
    const LIMIT: Duration = C::LIMIT;
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        // While it waits for a lock on the table, new readers wait behind it, also those of the other
        // place. So it does not wait for long, and tries again.
        sqlx::query("SET LOCAL lock_timeout = '1s'")
            .execute(tx.db())
            .await?;
        self.guard.check(tx.db()).await?;
        tx.run(&self.empty).await?;
        sqlx::query(
            "UPDATE kernel.index_state SET building = $2, building_version = $3, began_at = now(),
                 after_id = 0, written = 0, wanted = false
             WHERE name = $1",
        )
        .bind(self.guard.name)
        .bind(self.slot.0)
        .bind(self.version)
        .execute(tx.db())
        .await?;
        Ok(())
    }
}

pub(super) async fn begin<C: Command>(
    database: &Database,
    guard: Guard,
    empty: C,
    slot: Slot,
    version: i32,
) -> Result<(), CommandError> {
    let begin = Begin {
        guard,
        empty,
        slot,
        version,
    };
    database.execute(&guard.caller(), &begin).await
}

/// Readers use the new place from now on.
struct Switch(Guard);

impl Command for Switch {
    const NAME: &'static str = "kernel.switch_index";
    const ACCESS: Access = Access::Needs(&MAINTAIN);
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        self.0.check(tx.db()).await?;
        let id: i64 = sqlx::query_scalar(
            "UPDATE kernel.index_state SET slot = building, version = building_version,
                 switched_at = clock_timestamp(), building = NULL, building_version = NULL,
                 began_at = NULL
             WHERE name = $1 RETURNING id",
        )
        .bind(self.0.name)
        .fetch_one(tx.db())
        .await?;
        tx.record("kernel.index", id, "switched");
        Ok(())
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
                if self.may_begin(&state) {
                    self.begin().await?;
                } else {
                    // Then there is no unfinished rebuild that has missed changes.
                    let want = Want {
                        name: self.kind.name,
                    };
                    self.database.execute(&self.guard.caller(), &want).await?;
                }
                self.reader.finish_rebuild().await?;
                return Ok(true);
            }
            batch => batch?,
        };
        let state = self.state().await?;
        if !batch.is_empty() {
            let mut records = (self.kind.affected)(&self.database, batch.changes()).await?;
            records.sort_unstable();
            records.dedup();
            let slots: Vec<_> = state
                .slot
                .into_iter()
                .chain(state.building)
                .map(Slot)
                .collect();
            for some in records.chunks(RECORDS_AT_ONCE) {
                self.write(&slots, some, Written::Changes).await?;
            }
            // After a crash before this, the same changes come again, and are written again.
            self.reader.finish(&batch).await?;
        }
        if let Some(building) = state.building
            && state.building_version == Some(self.kind.version)
        {
            self.build(Slot(building), state.after_id).await?;
            return Ok(true);
        }
        // `None` if it was never complete.
        let is_old = state.version < Some(self.kind.version);
        if (is_old || state.wanted || state.building.is_some()) && self.may_begin(&state) {
            self.begin().await?;
            return Ok(true);
        }
        Ok(!batch.is_empty())
    }

    /// Not while somebody can still read the place that was left last.
    fn may_begin(&self, state: &State) -> bool {
        let keep = self.kind.keep_old.as_secs_f64();
        state.age.is_none_or(|age| age >= keep)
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

    /// Begins to fill the place that nobody reads.
    async fn begin(&self) -> Result<(), CommandError> {
        let slot = self.state().await?.slot;
        let slot = slot.map_or(Slot(0), |slot| Slot(slot).other());
        tracing::info!(
            index = self.kind.name,
            version = self.kind.version,
            "builds everything"
        );
        (self.kind.empty)(&self.database, self.guard, slot, self.kind.version).await
    }

    /// Writes the next records of the rebuild, or ends it.
    async fn build(&self, slot: Slot, after: i64) -> Result<(), CommandError> {
        let limit = i64::try_from(RECORDS_AT_ONCE).unwrap_or(i64::MAX);
        let records = (self.kind.records)(&self.database, after, limit).await?;
        let Some(last) = records.last() else {
            return self.switch().await;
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
            self.switch().await?;
        }
        Ok(())
    }

    async fn switch(&self) -> Result<(), CommandError> {
        let switch = Switch(self.guard);
        self.database.execute(&self.guard.caller(), &switch).await?;
        tracing::info!(index = self.kind.name, "is complete");
        Ok(())
    }
}
