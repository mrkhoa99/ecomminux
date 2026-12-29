# HTTP Contract: Promotion rules

The general rules are in the [HTTP API rules](../../008-http-api-rules/spec.md). `promotion.view` is needed to read, and `promotion.edit` to change.

## Promotions

`POST /v1/admin/promotion/promotions` adds one, and `PUT /v1/admin/promotion/promotions/{id}` replaces everything except the market.

```json
{
  "market": "1", "name": "Shirts", "starts_at": "2027-01-08T00:00:00Z", "ends_at": "2027-01-15T00:00:00Z",
  "percent": "10", "categories": ["5"], "minimum": {"amount": "100.00", "currency": "EUR"},
  "most": {"amount": "50.00", "currency": "EUR"}, "combines": false
}
```

```json
{"id": "1", "version": "1"}
```

| Field | Meaning |
|---|---|
| `percent` | such as `10` or `12.5`, up to 4 decimals. Or `amount`, or `buy` and `free`. Exactly one of the three |
| `products`, `categories` | up to 1,000 IDs each. Without both, it is for all products |
| `minimum`, `most`, `starts_at`, `ends_at`, `combines` | optional |

`PUT` also needs the `version`, and has no `market`. A field that is missing is taken away.

| Error | When |
|---|---|
| 422 `market`: `unknown` | |
| 422 `name`: `required`, `too_long`, `invalid` | |
| 422 `percent`: `required`, `invalid` | None of the three kinds, or not more than 0 and up to 100 |
| 422 `amount`, `buy`: `too_many` | More than one kind |
| 422 `amount`, `minimum`, `most`: `invalid`, `wrong_currency` | Not more than zero, or not the currency of the market |
| 422 `buy`, `free`: `required`, `invalid` | One is missing, or not 1 to 1,000 |
| 422 `most`: `not_allowed` | With `amount`, which is a limit itself |
| 422 `products`, `categories`: `too_many`, `unknown` | More than 1,000, or a new ID that does not exist. A deleted category can stay |
| 422 `starts_at`, `ends_at`: `invalid` | |
| 404, 409 | Unknown promotion, or changed since it was read |

`GET /v1/admin/promotion/promotions/{id}` gives one with all fields. `GET /v1/admin/promotion/promotions?market=1` is a list with `limit` and `after`, without `products` and `categories`.

## Try a cart

`GET /v1/admin/promotion/markets/{market}/discounts?lines=11:2,12:1&at=2027-01-09T12:00:00Z`

`lines` has up to 100 variants with their quantities. Without `at`, it is now.

```json
{
  "lines": [
    {"variant": "11", "quantity": 2, "total": {"amount": "120.00", "currency": "EUR"}, "discount": {"amount": "12.00", "currency": "EUR"}},
    {"variant": "12", "quantity": 1, "total": null, "discount": null}
  ],
  "total": {"amount": "120.00", "currency": "EUR"},
  "discount": {"amount": "12.00", "currency": "EUR"},
  "discounts": [
    {"promotion": "1", "name": "Shirts", "amount": {"amount": "12.00", "currency": "EUR"},
      "lines": [{"variant": "11", "amount": {"amount": "12.00", "currency": "EUR"}}]}
  ],
  "others": [{"promotion": "2", "name": "Mugs", "reason": "no_products"}]
}
```

- `total` is before discounts. The buyer pays `total` less `discount`.
- A line without a price has `null`, and is not part of the calculation.
- The reasons are in the [data model](../data-model.md#why-a-promotion-does-not-count).

| Error | When |
|---|---|
| 422 `lines`: `required`, `invalid`, `too_many`, `repeated`, `too_large` | None, not `ID:quantity`, more than 100, a variant twice, or a total that does not fit |
| 422 `at`: `past` | |
| 404 | Unknown market |
