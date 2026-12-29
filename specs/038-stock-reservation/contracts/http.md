# HTTP Contract: Stock reservation

It adds to the [contract of stock levels](../../037-stock-levels/contracts/http.md). The permissions are the same.

## Locations of a market

`GET /v1/admin/inventory/markets/{market}/locations` answers `{"version": "1", "locations": ["1", "2"]}`. `version` is `null` if nobody has set them.

`PUT` to the same address with `{"version": "1", "locations": ["2", "1"]}` needs `inventory.manage_locations`, and answers `{"version": "2"}`. `version` is missing the first time.

## Levels

Each level of a product and of a location also has `reserved`:

```json
{"location": "1", "quantity": 12, "reserved": 3, "version": "4"}
```

Entries of the history have `order`, which is `null` for all but `shipped`.

## Who holds the pieces

`GET /v1/admin/inventory/locations/{id}/variants/{variant}/reservations` is a list with `limit` and `after`: `{"order": "70", "quantity": 3}`.

## Errors

| Error | When |
|---|---|
| 422 `locations`: `too_many` | More than 100 |
| 422 `locations[1]`: `unknown`, `repeated` | |
| 409 | The locations were changed since they were read |
| 404 | Unknown market, location or variant in the address |

## For modules

There are no requests to reserve, because only orders do it.

```rust
tx.run(&ReserveStock { order, market, lines: vec![StockLine { variant, quantity }] }).await?;
tx.run(&ReleaseStock { order }).await?;
tx.run(&ShipStock { order, location, lines }).await?;

pub async fn available_stock(database, market, variants: &[i64]) -> Vec<AvailableStock>;
// variant, and pieces: Option<i64>, which is None if it needs no stock
pub async fn reserved_stock(db, order) -> Vec<ReservedStock>; // variant, location, quantity
```

| Problem | When |
|---|---|
| `lines`: `required`, `too_many` | None, or more than 1,000 |
| `lines[1].variant`: `unknown`, `repeated` | |
| `lines[1].quantity`: `invalid` | Not 1 to 1,000,000,000 |
| `lines[1].quantity`: `not_enough` | More than is available, or a parcel with more than the level |
| `lines[1].quantity`: `not_reserved` | A parcel with more than is reserved |
| Conflict | The order has a different reservation |
