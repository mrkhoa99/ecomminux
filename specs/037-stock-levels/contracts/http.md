# HTTP Contract: Stock levels

The general rules are in the [HTTP API rules](../../008-http-api-rules/spec.md).

| Permission | For |
|---|---|
| `inventory.view` | reading |
| `inventory.edit` | counts, corrections and files |
| `inventory.manage_locations` | adding and changing locations |

## Locations

`POST /v1/admin/inventory/locations` with `{"code": "paris", "name": "Warehouse in Paris"}`, and `PUT /v1/admin/inventory/locations/{id}` with `{"version": "1", "name": "Paris"}`, answer `{"id": "1", "version": "1"}`.

`GET /v1/admin/inventory/locations` is a list with `limit` and `after`: `{"id": "1", "version": "1", "code": "paris", "name": "Paris"}`.

## Counts

`PUT /v1/admin/inventory/locations/{id}/levels` sets 1 to 1,000 levels:

```json
{"levels": [{"variant": "11", "quantity": 12, "version": "3"}, {"variant": "12", "quantity": 0}], "note": "Inventory 2027"}
```

`version` is missing if there was no level. The answer has the levels in the order of the request:

```json
{"levels": [{"variant": "11", "quantity": 12, "version": "4"}, {"variant": "12", "quantity": 0, "version": "1"}]}
```

## Corrections

`POST /v1/admin/inventory/locations/{id}/changes` changes 1 to 1,000 levels, and has the same answer:

```json
{"changes": [{"variant": "11", "change": -2}], "reason": "damaged", "note": "Water"}
```

`reason` is `received` or `returned`, which add, `damaged` or `lost`, which take away, or `other`. A variant without a level begins at zero.

## Reading

`GET /v1/admin/inventory/products/{id}/levels`:

```json
{"variants": [{"id": "11", "sku": "TS-S", "levels": [{"location": "1", "quantity": 12, "version": "4"}]}]}
```

`GET /v1/admin/inventory/locations/{id}/levels` is a list with `limit` and `after`: `{"variant": "11", "product": "4", "sku": "TS-S", "quantity": 12, "version": "4"}`.

`GET /v1/admin/inventory/variants/{variant}/changes?location=1` is a list with `limit` and `after`, the newest first. `location` is optional:

```json
{"id": "9", "location": "1", "change": -2, "quantity": 10, "reason": "damaged", "note": "Water", "at": "2027-01-08T09:30:00.123456Z"}
```

## Files

`POST /v1/admin/inventory/levels` loads lines of JSON, as in [bulk changes](../../019-bulk-changes/contracts/http.md):

```json
{"sku": "TS-S", "levels": {"paris": 12, "lyon": 0}}
```

## Errors

| Error | When |
|---|---|
| 422 `code`: `invalid`, `taken` | |
| 422 `name`: `required`, `too_long`, `invalid` | |
| 422 `levels`, `changes`: `required`, `too_many` | None, or more than 1,000 |
| 422 `levels[2].variant`: `unknown`, `repeated` | At most 20 problems in one answer |
| 422 `levels[2].quantity`: `invalid` | Not 0 to 1,000,000,000 |
| 422 `changes[2].change`: `invalid`, `wrong_direction`, `not_enough`, `too_large` | Zero or too large, against the reason, or the level would be below zero or above the highest |
| 422 `note`: `too_long` | |
| 422 `sku`, `levels.lyon`: `unknown` | In a file |
| 409 | A level or a location was changed since it was read |
| 404 | Unknown location, product or variant in the address |

## For modules

```rust
pub async fn stock_levels(db, variants: &[i64]) -> Vec<StockLevel>; // variant, location, quantity
pub async fn locations(db) -> Vec<LocationInfo>;
```
