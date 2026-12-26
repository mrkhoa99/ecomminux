# Contract: Indexes

## New in `Index`

```rust
/// The tables of this place. The platform locks them before they are emptied. Before the place is
/// read, it collects statistics about them, so that PostgreSQL reads them in the best way from the
/// beginning.
fn tables(slot: Slot) -> &'static [&'static str];
```

`affected` returns the most important records first. The first 500 are written at once, and the others in parts.

## Status

`/status` has a new field for each index:

```json
{"name": "search.products", "state": "ready", "version": 1, "written": null, "building_seconds": null, "waiting": 181500}
```

`ecomminux indexes list` shows it as `181500 records wait`, if there are any.
