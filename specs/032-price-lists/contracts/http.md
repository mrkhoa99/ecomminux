# HTTP contract: Price lists

The general rules are in the [HTTP API rules](../../008-http-api-rules/spec.md). `pricing.view` is needed to read, and `pricing.edit` to change.

## Lists

`POST /v1/admin/pricing/price-lists` adds a list, and `PUT /v1/admin/pricing/price-lists/{id}` replaces its name and period.

```json
{"market": "1", "name": "Weekend", "starts_at": "2027-01-08T00:00:00Z", "ends_at": "2027-01-11T00:00:00Z"}
{"version": "1", "name": "Weekend", "starts_at": "2027-01-08T00:00:00Z"}
```

- Without `starts_at`, the list is a draft. Without `ends_at`, it has no end.
- The answer is `{"id": "3", "version": "1"}`.
- Errors: 404, 409 `conflict`, 422 `market`: `unknown`, `name`: `required`, `too_long`, `invalid`, `starts_at`: `invalid`, `running`, `ends_at`: `invalid`.

`GET /v1/admin/pricing/price-lists?market=1` is a list with `limit` and `after`. `market` is optional.

```json
{"items": [{"id": "3", "version": "1", "market": "1", "name": "Weekend", "starts_at": "2027-01-08T00:00:00Z", "ends_at": null}], "next": null}
```

## Prices of a list

`PUT /v1/admin/pricing/price-lists/{id}/prices` works like [setting base prices](../../031-base-prices/contracts/http.md#set-prices), with a quantity:

```json
{"prices": [
  {"variant": "11", "price": {"amount": "8.00", "currency": "EUR"}, "quantity": 10},
  {"variant": "11", "price": null, "quantity": 100, "version": "9"}
]}
```

Without `quantity`, it is 1. The answer is `{"prices": [{"variant": "11", "quantity": 10, "version": "12"}, …]}`. New errors: 404 for an unknown list, and 422 `prices[0].quantity`: `invalid`.

`GET /v1/admin/pricing/price-lists/{id}/prices` is a list, sorted by variant and quantity, with `variant`, `quantity`, `price` and `version`.

## The price that counts

`GET /v1/admin/pricing/markets/{market}/variants/{variant}/price?quantity=1&at=2027-01-09T12:00:00Z`

```json
{"price": {"amount": "7.00", "currency": "EUR"}, "list": "3", "former": {"amount": "9.00", "currency": "EUR"}}
```

- Without `quantity`, it is 1. Without `at`, it is now. A time in the past is refused with 422 `at`: `past`, because lists do not know their old prices for larger quantities.
- `list` is `null` for the base price. `former` is `null` if there is none.
- All three are `null` if the variant has no price. An unknown market or variant is 404.
