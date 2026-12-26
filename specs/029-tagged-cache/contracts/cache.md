# Contract: Tagged cache

## For modules

```rust
// Keeps the answer, or gives the kept one.
let body: Arc<[u8]> = database.cached("people.list:fr", || async {
    let people = load(&database).await?;
    let tags = people.iter().map(|person| format!("people.person:{}", person.id)).collect();
    Ok(Answer { body: serde_json::to_vec(&people)?, tags })
}).await?;

// In a command. It counts exactly if the command is saved.
tx.clear("people.person:12");
```

- The name must have everything that the answer depends on: language, channel, filters, and the permissions if they matter.
- The answer must only use data that was loaded inside the function.
- A tag that no answer has can be cleared too.

## For operators

| Setting | Meaning |
|---|---|
| `--cache-mb`, `ECOMMINUX_CACHE_MB` | how much memory the answers of this copy may take. 64 without it, and 0 switches the cache off |

`/status` on the operator address has, for the roles `server` and `all`:

```json
{"cache": {"works": true, "answers": 1204, "megabytes": 31, "found": 88120, "made": 2310}}
```

`works` is false while the copy does not know the latest clears. `cache` is `null` without a cache.
