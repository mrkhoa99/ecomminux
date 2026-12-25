# Follow changes

A reader follows the change log and does its own work, such as updating search or clearing a cache. It never
misses a saved change. This guide shows one that keeps a list of people's names in lowercase, for searching.

## The work

The work is a normal command. It loads the current data, because an entry says only *what* changed:

```rust
struct UpdateNames {
    ids: Vec<i64>,
}

impl Command for UpdateNames {
    const NAME: &'static str = "search.update_names";
    const ACCESS: Access = Access::Needs(&UPDATE); // a permission that the module declares
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        sqlx::query(
            "INSERT INTO search.name (id, name) SELECT id, lower(name) FROM people.person WHERE id = ANY ($1)
             ON CONFLICT (id) DO UPDATE SET name = excluded.name",
        )
        .bind(&self.ids)
        .execute(tx.db())
        .await?;
        tx.nothing_to_record(); // a copy of data that is already in the log
        Ok(())
    }
}
```

The example reads `people.person` directly to stay short. A real module asks the `people` module through its
`api.rs`.

## The reader

```rust
async fn follow_people(database: &Database) -> Result<(), ReaderError> {
    let Some(mut reader) = database.reader("search", &["people.person"]).await? else {
        return Ok(()); // another copy is already doing this
    };
    loop {
        match reader.next(500).await {
            Ok(batch) if batch.is_empty() => return Ok(()), // call again after a short pause
            Ok(batch) => {
                let ids = batch.changes().iter().map(|change| change.record_id).collect();
                reader.finish_with(&batch, &UpdateNames { ids }).await?;
            }
            Err(ReaderError::MustRebuild) => {
                reader.begin_rebuild().await?;
                let ids = sqlx::query_scalar("SELECT id FROM people.person")
                    .fetch_all(database.read())
                    .await?;
                database.execute(&Caller::system("search"), &UpdateNames { ids }).await?;
                reader.finish_rebuild().await?;
            }
            Err(error) => return Err(error),
        }
    }
}
```

A new reader starts with `MustRebuild`, because the shop may already have data. A large shop loads the data in
smaller parts. Running readers in the background comes with spec F8.

## Work outside the database

`finish_with` saves the work and the reader's place together, so the work counts exactly once. A web request
cannot join a transaction. Send it first, then call `reader.finish(&batch)`. After a crash the same changes can
come again, so send `change.id` too, and let the receiver ignore an ID that it has seen.

## Rules

- Load the current data. The record may have changed again, or be gone.
- Never do network work inside the command that you give to `finish_with`.
- When you no longer use a reader, call `database.remove_reader(name)`.
- Entries are kept for 7 days, when `remove_old_changes` runs. A reader that stopped for longer must rebuild.
- Readers need a direct connection to PostgreSQL, not PgBouncer in transaction mode.
- A major upgrade of PostgreSQL gives the server a new identity, so all readers rebuild after it.

To see how far behind each reader is, look at `readers` in `/status` on the operator address.
