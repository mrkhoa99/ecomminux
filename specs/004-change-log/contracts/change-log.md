# Contract: Change Log

The names are final when this spec is done.

## Recording, in a command

```rust
async fn run(&self, tx: &mut Tx) -> Result<i64, CommandError> {
    let id = /* INSERT ... RETURNING id */;
    tx.record("people.person", id, "created");
    Ok(id)
}
```

If there is nothing for readers to know:

```rust
tx.nothing_to_record();
```

## Reading

```rust
let kinds = &["catalog.product"]; // empty: every kind
let Some(mut reader) = database.reader("search", kinds).await? else {
    return Ok(()); // another copy is working
};

let batch = reader.next(500).await?;   // Err(MustRebuild) if it missed something
for change in batch.changes() { /* change.id, kind, record_id, action, saved_at */ }
```

Then finish the batch in one of two ways:

```rust
reader.finish_with(&batch, &UpdateSearch { products }).await?; // work and position saved together
reader.finish(&batch).await?;                                  // after work outside the database
```

## Rebuilding

```rust
reader.begin_rebuild().await?;  // new changes are kept from this moment
// load all current data
reader.finish_rebuild().await?; // fails if entries were removed meanwhile
```

If the program is killed between the two, the reader must rebuild again.

## For operators

- `GET /status` on the operator address gets a `readers` list: name, state, waiting entries, and age of the oldest in seconds. It is `null` if the database does not answer within 2 seconds.
- `database.remove_old_changes(keep)` removes entries older than `keep`. `KEEP_CHANGES` is the default, 7 days. F14 runs it on a schedule.
- `database.remove_reader(name)` removes a reader that is no longer used.

## Promises

1. A saved change has its entry. An unsaved change has none.
2. A reader gets every entry of its kinds at least once, or `MustRebuild`. Never a silent gap.
3. Entries of one record arrive in the order of saving, if its commands lock that record.
4. After a crash, a batch can come again with the same IDs.
5. `finish` and `finish_with` fail with `Conflict` if the reader must rebuild or another copy moved it. Nothing is saved then. The next `next` says `MustRebuild` if that is the reason.

## Rules for the author

1. Record the main record, not its parts: `catalog.product`, not its price row. If you edit only a part, lock the main record first with `FOR UPDATE`.
2. Load current data for the IDs in a batch. The record may have changed again, or be gone.
3. Never do network work inside the command given to `finish_with`.
