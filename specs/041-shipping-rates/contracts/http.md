# HTTP Contract: Shipping rates

The general rules are in the [HTTP API rules](../../008-http-api-rules/spec.md). `shipping.view` is needed to read, and `shipping.edit` to change.

## Methods

`POST /v1/admin/shipping/methods` adds one, and `PUT /v1/admin/shipping/methods/{id}` replaces everything except the market and the code.

```json
{
  "market": "1", "code": "standard", "name": "Standard", "active": true,
  "countries": ["FR", "BE"], "not_postcodes": ["20"],
  "free_from": {"amount": "50.00", "currency": "EUR"},
  "rates": [
    {"up_to": 1000, "price": {"amount": "4.90", "currency": "EUR"}},
    {"up_to": 10000, "price": {"amount": "7.90", "currency": "EUR"}}
  ]
}
```

```json
{"id": "1", "version": "1"}
```

| Field | Meaning |
|---|---|
| `active` | without it, no |
| `countries` | of the market. Without it, all of them |
| `only_postcodes`, `not_postcodes` | how a postcode begins, up to 100 each |
| `rates` | 1 to 50, from light to heavy. `up_to` is in grams, and the last one can be without it |

`PUT` also needs the `version`, and has no `market` and `code`. A field that is missing is taken away.

| Error | When |
|---|---|
| 422 `market`: `unknown` | |
| 422 `code`: `invalid`, `taken` | |
| 422 `name`: `required`, `too_long`, `invalid` | |
| 422 `countries[0]`: `unknown`, `repeated` | Not in the market. One that the method has already can stay |
| 422 `only_postcodes`, `not_postcodes`: `too_many`; `only_postcodes[0]`: `invalid` | Not 1 to 12 letters and digits |
| 422 `free_from`, `rates[0].price`: `invalid`, `wrong_currency` | Below zero, or not the currency of the market. `free_from` cannot be zero |
| 422 `rates`: `invalid`; `rates[0].up_to`: `required`, `invalid` | Not 1 to 50. Not the last one, and no limit. Not more than the one before, or above 1,000,000,000 |
| 404, 409 | Unknown method, or changed since it was read |

`GET /v1/admin/shipping/methods/{id}` gives one. `GET /v1/admin/shipping/methods?market=1` is a list with `limit` and `after`.

## Weights

`PUT /v1/admin/shipping/weights` sets up to 1,000. `null` takes one away. The answer is how many have changed.

```json
{"weights": [{"variant": "11", "grams": 350}, {"variant": "12", "grams": null}]}
```

```json
{"changed": 2}
```

| Error | When |
|---|---|
| 422 `weights`: `invalid` | Not 1 to 1,000 |
| 422 `weights[0].variant`: `unknown`, `repeated`; `weights[0].grams`: `invalid` | Not 1 to 1,000,000,000 |

`GET /v1/admin/shipping/weights?variants=11,12` gives those of up to 1,000 variants: `{"weights": [{"variant": "11", "grams": 350}]}`. Variants without a weight are left out.

## Try it

`GET /v1/admin/shipping/markets/{market}/rates?lines=11:2,12:1&country=FR&postcode=75001`

```json
{
  "needed": true, "grams": 1050,
  "methods": [{"code": "standard", "name": "Standard", "price": {"amount": "7.90", "currency": "EUR"}}],
  "others": [{"code": "islands", "name": "Islands", "reason": "postcode"}]
}
```

- `needed` is `false` if nothing is shipped. Then there are no methods.
- `grams` is `null` if a shipped variant has no weight.
- The reasons are in the [data model](../data-model.md#why-a-method-is-not-offered).

| Error | When |
|---|---|
| 422 `lines`: `required`, `invalid`, `too_many`, `repeated`, `unknown`, `too_large` | None, not `ID:quantity`, more than 100, a variant twice, one that does not exist, or a value that does not fit |
| 422 `country`: `unknown` | Not in the market |
| 422 `postcode`: `invalid` | Not up to 12 letters and digits, with spaces or hyphens |
| 404 | Unknown market |
| 503 | A company did not answer within 5 seconds |
