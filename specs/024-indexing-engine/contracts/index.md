# Contract: Index

## For modules

```rust
pub trait Index: 'static {
    const NAME: &'static str;             // `<module>.<index>`
    const VERSION: i32;                   // from 1. Count it up to build everything again
    const KINDS: &'static [&'static str]; // changes to follow
    const KEEP_OLD: Duration;             // usually 60 seconds
    type Write: Command;
    type Empty: Command;

    fn affected(database, changes) -> Vec<i64>;       // usually the records of the changes
    fn records(database, after, limit) -> Vec<i64>;   // the next records, in the order of their IDs. Fewer than `limit` are the last
    fn write(slot, records) -> Self::Write;           // write their current data, and remove those that are gone
    fn empty(slot) -> Self::Empty;
}
```

- `Module::indexes` lists `IndexKind::of::<MyIndex>()`.
- `database.index_slot::<MyIndex>()` gives the place to read, or `Temporary(Unavailable)` before the first one is complete.

## For operators

```bash
ecomminux indexes list                        # name, state, version, written records
ecomminux indexes rebuild search.products
```

`/status` on the operator address has `indexes`:

```json
{"name": "search.products", "state": "rebuilding", "version": 1, "written": 40000, "building_seconds": 12}
```

`version` is the one that is read. `written` and `building_seconds` are `null` if nothing is being built.
