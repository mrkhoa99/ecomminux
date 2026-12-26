# Keep answers

Some answers take long to make and are asked for all the time. A module can keep them in memory. This guide keeps the number of
people in the `people` module of `examples/hello`.

**1. Keep the answer with its tags.** A tag names something that the answer was made from:

```rust
use ecomminux_kernel::cache::Answer;

let body = read.database.cached("people.count", || async {
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM people.person")
        .fetch_one(read.database.read())
        .await?;
    Ok(Answer {
        body: count.to_string().into_bytes(),
        tags: vec!["people.people".to_owned()],
    })
}).await?;
```

**2. Clear the tag** in every command that changes the data, such as `AddPerson`:

```rust
tx.clear("people.people");
```

If the command is saved, the answer is gone on every copy of the program within one second. If it fails, nothing is cleared.

## Rules

- **Never keep a cart, stock, or a price for the checkout.** An answer can be one second old.
- The name must have everything that the answer depends on, such as the language, the channel and the filters. If the
  answer depends on what the caller may see, that belongs in the name too. Otherwise somebody gets the answer of somebody else.
- Load all data inside the function. Data from before it may be older than the platform knows.
- Tags are for the whole project, so begin them with your module: `people.person:12`.
- Clear the tag in the command that changes what the answer is made from. If the answer is read from an
  [index](keep-an-index.md), that is the command that writes the index, not the one that edits the product.
- An answer that changes with time alone, such as a price until midnight, cannot be kept yet.

## For operators

Each copy keeps up to 64 megabytes. `ECOMMINUX_CACHE_MB` changes that, and 0 switches the cache off. If there is no room, the answers
that nobody asked for the longest time go first. An answer that needs more than a tenth of the room is not kept.

`/status` on the operator address shows how it works:

```json
{"cache": {"works": true, "answers": 1204, "megabytes": 31, "found": 88120, "made": 2310}}
```

| Field | Meaning |
|---|---|
| `works` | false while this copy cannot read what was cleared. Then every answer is made, so they are right but slower |
| `found`, `made` | how often an answer was there, and how often it had to be made, since the start |

## How it works

Clears are rows in the database, saved together with the change. Each copy reads new ones four times in a second. If it could not
do so for a second, it does not use its answers. The reasons are in the
[research of the spec](../../specs/029-tagged-cache/research.md).
