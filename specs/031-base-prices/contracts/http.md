# HTTP contract: Base prices

The general rules are in the [HTTP API rules](../../008-http-api-rules/spec.md). `pricing.view` is needed to read, and `pricing.edit` to change.

## Set prices

`PUT /v1/admin/pricing/markets/{market}/base-prices`

```json
{"prices": [
  {"variant": "11", "price": {"amount": "19.90", "currency": "EUR"}},
  {"variant": "12", "price": {"amount": "21.90", "currency": "EUR"}, "version": "8"},
  {"variant": "13", "price": null, "version": "9"}
]}
```

- 1 to 1,000 variants. Either all are saved or none.
- `version` is the one that the client has read. Leave it out if there was no price.
- `null` removes the price. `"0"` means free.

The answer has the new versions in the same order: `{"prices": [{"variant": "11", "version": "10"}, …]}`. It is `null` for a removed price.

| Error | Meaning |
|---|---|
| 409 `conflict` | a price has changed since it was read |
| 422 `prices[0].variant`: `unknown`, `repeated` | |
| 422 `prices[0].price`: `wrong_currency`, `negative`, `too_large` | |
| 422 `market`: `unknown` | |
| 422 `prices`: `invalid` | none, or more than 1,000 |

## Read the prices of a product

`GET /v1/admin/pricing/products/{id}/base-prices`

```json
{"variants": [
  {"id": "11", "sku": "TS-S", "prices": [
    {"market": "1", "price": {"amount": "19.90", "currency": "EUR"}, "version": "10"}
  ]},
  {"id": "12", "sku": "TS-M", "prices": []}
]}
```

## Missing prices

`GET /v1/admin/pricing/markets/{market}/missing-prices` is a list, with `limit` and `after`.

```json
{"items": [{"variant": "12", "product": "4", "sku": "TS-M"}], "next": null}
```

## Load a file

`POST /v1/admin/pricing/base-prices` works like [loading products](../../019-bulk-changes/contracts/http.md#the-answer): `application/jsonl`, one line for each SKU, and a result for each.

```json
{"sku": "TS-S", "prices": {"eu": {"amount": "19.90", "currency": "EUR"}, "jp": {"amount": "3200", "currency": "JPY"}}}
{"sku": "TS-M", "prices": {"eu": null}}
```

- The markets have their codes. A market that is not there stays as it is, and `null` removes the price.
- `key` in the answer is the SKU, and `id` is the variant.
- `added` means that the variant had no price in these markets before.
