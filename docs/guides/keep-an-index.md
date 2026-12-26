# Keep an index

An index is a copy of data in a form that is fast to read. The platform builds it, keeps it up to date, and can build it
again while people read it. This guide adds one to the `people` module in `examples/hello`: names in lowercase, for searching.

If you only need to react to changes, a [follower](follow-changes.md) is simpler.

## Two places

During a rebuild, there are two copies: the old one, which is read, and the new one, which is being filled. The platform
calls them **slots**, 0 and 1. Your table has the slot as a column.

**1. Write the storage change** in `examples/hello/migrations/people/0003_entry.sql`:

```sql
CREATE TABLE entry (
    slot smallint NOT NULL,
    id   bigint NOT NULL,
    name text NOT NULL,
    PRIMARY KEY (slot, id)
) PARTITION BY LIST (slot);
CREATE TABLE entry_0 PARTITION OF entry FOR VALUES IN (0);
CREATE TABLE entry_1 PARTITION OF entry FOR VALUES IN (1);
```

With two partitions, a slot is emptied at once.

**2. Write the commands** in `examples/hello/src/people.rs`. One writes the current data of some people, and removes those
that are gone. The other one empties a slot:

```rust
use ecomminux_kernel::index::{Index, IndexKind, Slot};

struct WriteEntries {
    slot: Slot,
    people: Vec<i64>,
}

impl Command for WriteEntries {
    const NAME: &'static str = "people.write_entries";
    const ACCESS: Access = Access::Needs(&INDEX);
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        for sql in [
            "DELETE FROM people.entry WHERE slot = $1 AND id = ANY ($2)",
            "INSERT INTO people.entry (slot, id, name)
             SELECT $1, id, lower(name) FROM people.person WHERE id = ANY ($2)",
        ] {
            sqlx::query(sql).bind(self.slot.number()).bind(&self.people).execute(tx.db()).await?;
        }
        tx.nothing_to_record(); // a copy of data that is already in the log
        Ok(())
    }
}

struct EmptyEntries {
    slot: Slot,
}

impl Command for EmptyEntries {
    const NAME: &'static str = "people.empty_entries";
    const ACCESS: Access = Access::Needs(&INDEX);
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        let sql = match self.slot.number() {
            0 => "TRUNCATE people.entry_0",
            _ => "TRUNCATE people.entry_1",
        };
        sqlx::query(sql).execute(tx.db()).await?;
        tx.nothing_to_record();
        Ok(())
    }
}
```

`INDEX` is a new permission, so that no other caller can run these commands:

```rust
const INDEX: Permission = Permission::new("people.index", "Keep the index of people");
```

Add it to `permissions()` of the module.

**3. Describe the index:**

```rust
struct Search;

impl Index for Search {
    const NAME: &'static str = "people.search";
    const VERSION: i32 = 1;
    const KINDS: &'static [&'static str] = &["people.person"];
    type Write = WriteEntries;
    type Empty = EmptyEntries;

    async fn records(database: &Database, after: i64, limit: i64) -> Result<Vec<i64>, CommandError> {
        let sql = "SELECT id FROM people.person WHERE id > $1 ORDER BY id LIMIT $2";
        Ok(sqlx::query_scalar(sql).bind(after).bind(limit).fetch_all(database.read()).await?)
    }

    fn write(slot: Slot, records: &[i64]) -> WriteEntries {
        WriteEntries { slot, people: records.to_vec() }
    }

    fn empty(slot: Slot) -> EmptyEntries {
        EmptyEntries { slot }
    }

    fn tables(slot: Slot) -> &'static [&'static str] {
        match slot.number() {
            0 => &["people.entry_0"],
            _ => &["people.entry_1"],
        }
    }
}
```

The platform collects statistics about the tables before a new slot is read. Without them, PostgreSQL could be very slow in
the first minute.

**4. List it** in `impl Module for People`:

```rust
fn indexes(&self) -> Vec<IndexKind> {
    vec![IndexKind::of::<Search>()]
}
```

**5. Read it.** Ask for the slot in each request, because it changes:

```rust
async fn find(database: &Database, start: &str) -> Result<Vec<i64>, CommandError> {
    let slot = database.index_slot::<Search>().await?;
    let sql = "SELECT id FROM people.entry WHERE slot = $1 AND starts_with(name, $2) ORDER BY id";
    Ok(sqlx::query_scalar(sql).bind(slot.number()).bind(start).fetch_all(database.read()).await?)
}
```

Before the first build is complete, `index_slot` returns an error, and the client hears that it should try again.

## When one change concerns many records

If the index had the city of each person, a new name for a city would concern everybody there. Add the kind of the city to
`KINDS`, and say who it is:

```rust
async fn affected(database: &Database, changes: &[Change]) -> Result<Vec<i64>, CommandError> {
    // the changed people first, then everybody in the changed cities
}
```

The first 500 are written at once. The others wait in a list, and the worker writes them in parts. It looks for new changes
before each part, so an edit does not wait for a large city.

## Rules

- **Count `VERSION` up when the content must change.** The next start of the program builds everything again.
- During an update, programs with the old version still read the index. So add columns first, and remove them in a later release.
- The new program also reads the old content until the rebuild is complete. If a request needs something that came with version 2,
  ask with `database.index_slot_since::<Search>(2)`. Until then, the client hears that it should try again.
- `write` loads the data itself. A record may have changed again, or be gone.
- `records` returns `limit` IDs if there are as many. Fewer mean the end, so never filter them afterwards.
- A read must be over after 50 seconds. The old slot is emptied one minute after a rebuild at the earliest. If you need longer,
  set `KEEP_OLD`.
- If you [keep answers](keep-answers.md) that read the index, clear their tags in `write`, but only if `slot.is_read()`. Nobody sees the other
  slot yet.
- The index is a second or two behind. Before you sell something, ask the module that owns the data.

## For operators

```bash
ecomminux indexes list
ecomminux indexes rebuild people.search
```

The rebuild needs a worker, and storage for a second copy. `/status` on the operator address shows under `indexes` how many
records are written, and how many wait after a change that concerns many. A worker that crashes loses nothing: another one goes on where it stopped.

If something else uses the tables for long, such as a backup, a rebuild waits for it. Edits still arrive.

If you go back to an older version of the program, it does not change the index any more. Run `indexes rebuild` then.
