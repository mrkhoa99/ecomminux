# Keep answers

Some answers take long to make and are asked for all the time. A module can keep them in memory, and make them once for everybody.

## A public endpoint

This is the usual way. Write `Endpoint::shared_read` instead of `Endpoint::read`, or `shared_list` instead of `list`:

```rust
Endpoint::shared_read("/count", "Counts the people", count_people),
```

```rust
async fn count_people(read: SharedRead<CountPeople>) -> Result<i64, CommandError> {
    read.depends_on("people.people");
    let sql = "SELECT count(*) FROM people.person";
    Ok(sqlx::query_scalar(sql).fetch_one(read.database.read()).await?)
}
```

`people.people` is a **tag**. It names something that the answer was made from. Clear it in every command that changes this, such as
`AddPerson`:

```rust
tx.clear("people.people");
```

If the command is saved, the answer is gone on every copy of the program within one second. If it fails, nothing is cleared.

- The endpoint is public, and the function does not get the caller, because everybody gets the same answer.
- Each address with its fields has its own answer. Errors are not kept.
- An answer without any tag is an error, because nobody could ever clear it.
- If time alone changes the answer, such as a price until midnight, call `read.good_for(time)` with the time that is left. Calculate it with
  the clock of the database.
- Browsers may keep the answer too, but ask each time whether it is still right. The platform does this with an `ETag`.

## Choose good tags

A tag that is too wide clears too much, and one that is too narrow leaves old data. A list needs two kinds: one for each record that it
shows, and one for the list itself, because a **new** record is not among those that it shows. `modules/search/src/tags.rs` is
a full example. It compares a product before and after a write, and clears only what is different.

The tags of the catalog, such as `channel(id)` and `ATTRIBUTES`, are in `catalog::api::tags`. If you read an
[index](keep-an-index.md), its name is a tag that the platform clears when a rebuild is complete.

## Anything else

To keep something that is not the answer of an endpoint, use the cache itself. This keeps the number of people:

```rust
use ecomminux_kernel::cache::Answer;

let body = read.database.cached("people.count", || async {
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM people.person")
        .fetch_one(read.database.read())
        .await?;
    Ok(Answer {
        body: count.to_string().into_bytes(),
        tags: vec!["people.people".to_owned()],
        good_for: None,
    })
}).await?;
```

The first text is the name of the answer. It must have everything that the answer depends on, such as the language, the channel and the
filters. If the answer depends on what the caller may see, that belongs in the name too. Otherwise somebody gets the answer of
somebody else.

## Rules

- **Never keep a cart, stock, or a price for the checkout.** An answer can be one second old.
- Load all data inside the function. Data from before it may be older than the platform knows.
- Tags are for the whole project, so begin them with your module: `people.person:12`.
- Clear the tag in the command that changes what the answer is made from. If the answer is read from an
  [index](keep-an-index.md), that is the command that writes the index, not the one that edits the product.
- No answer is given for longer than 10 minutes, even if nobody clears it.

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
