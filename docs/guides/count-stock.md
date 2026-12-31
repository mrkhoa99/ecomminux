# Count stock

A **location** is a place with goods, such as a warehouse or a store. The **stock level** is how many pieces of a variant are there. This guide is for developers of clients, and of
modules that need stock.

**In the [admin](run-the-admin.md)**, the page of a product shows its stock. Open a variant to correct it, and to see what has happened and which orders hold it. "Count" is for all
variants of the product at one location, and "Stock" in the menu lists what was counted at a location. "Locations" adds and renames them, and the page of a market chooses which of them send its orders.

You need a key with the permissions `inventory.view`, `inventory.edit` and `inventory.manage_locations`, see [Control access](control-access.md).

**1. Add a location.** Its code never changes, because files use it:

```bash
curl -X POST http://127.0.0.1:4000/v1/admin/inventory/locations \
  -H "Authorization: Bearer $KEY" -H "Idempotency-Key: location-1" -H "Content-Type: application/json" \
  -d '{"code": "paris", "name": "Warehouse in Paris"}'
```

**2. Enter a count** of up to 1,000 variants. Either all are saved or none:

```bash
curl -X PUT http://127.0.0.1:4000/v1/admin/inventory/locations/1/levels \
  -H "Authorization: Bearer $KEY" -H "Idempotency-Key: count-1" -H "Content-Type: application/json" \
  -d '{"levels": [{"variant": "11", "quantity": 12}]}'
```

**3. Correct it** when something happens. `change` is below zero to take pieces away:

```bash
curl -X POST http://127.0.0.1:4000/v1/admin/inventory/locations/1/changes \
  -H "Authorization: Bearer $KEY" -H "Idempotency-Key: change-1" -H "Content-Type: application/json" \
  -d '{"changes": [{"variant": "11", "change": -2}], "reason": "damaged", "note": "Water"}'
```

The reason is `received` or `returned` to add, `damaged` or `lost` to take away, or `other`.

**4. Read the levels** of a product, with their versions:

```bash
curl -H "Authorization: Bearer $KEY" http://127.0.0.1:4000/v1/admin/inventory/products/4/levels
```

To count again, send the `version` that you have read. If the level has changed since then, the answer is `409`. Read it again, and look at the shelf again.

**5. See what happened**, the newest first:

```bash
curl -H "Authorization: Bearer $KEY" http://127.0.0.1:4000/v1/admin/inventory/variants/11/changes
```

Who did it is in the [audit record](read-the-audit-record.md).

## Sell from a location

Nothing can be sold before a market has locations. The first choice is first:

```bash
curl -X PUT http://127.0.0.1:4000/v1/admin/inventory/markets/2/locations \
  -H "Authorization: Bearer $KEY" -H "Idempotency-Key: market-1" -H "Content-Type: application/json" \
  -d '{"locations": ["1", "2"]}'
```

To change them later, `GET` the same address first, and send its `version`.

## Load a file

If another program has your stock, send all levels, by SKU and the code of the location. Do it again whenever something has changed:

```bash
cat > stock.jsonl <<END
{"sku": "TS-S", "levels": {"paris": 12, "lyon": 0}}
{"sku": "TS-M", "levels": {"paris": 7}}
END
curl -X POST http://127.0.0.1:4000/v1/admin/inventory/levels \
  -H "Authorization: Bearer $KEY" -H "Content-Type: application/jsonl" --data-binary @stock.jsonl
```

The answer has a result for each line, as in [Load products](load-products.md). Locations that a line does not name stay as they are.

## Good to know

- **Count or correct?** Correct what you know: "two are broken". Count when you have looked at the whole shelf.
- **No level is not zero.** It means that nobody has counted the variant there.
- **The file wins over staff.** It has no versions.
- **A level is what is on the shelf**, with the pieces that orders have reserved. Count and send those too. `reserved` says how many they are.
- **You can count less than is reserved.** Then nothing more is sold, and `GET /v1/admin/inventory/locations/1/variants/11/reservations` has the orders that wait for the pieces.
- Shoppers do not see levels.

## For developers of modules

```rust
let levels = inventory::api::stock_levels(tx.db(), &[variant]).await?;
```

- A level that is not in the answer was never entered. Do not treat it as zero or as endless.
- The answer is true at this moment only. Never decide with it whether somebody can buy the last piece. For orders, see [Reserve stock](reserve-stock.md).
- To keep a copy, [follow](follow-changes.md) the kind `inventory.variant`. Its ID is the one of the variant.

All requests and errors are in the [contract](../../specs/037-stock-levels/contracts/http.md).
