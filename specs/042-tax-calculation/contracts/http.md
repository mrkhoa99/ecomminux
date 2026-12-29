# HTTP Contract: Tax calculation

The general rules are in the [HTTP API rules](../../008-http-api-rules/spec.md). `tax.view` is needed to read, and `tax.edit` to change.

## Rates of a country

`PUT /v1/admin/tax/countries/FR` replaces all of them. The first time, there is no `version`.

```json
{
  "version": "1",
  "rates": [
    {"class": "standard", "percent": "20"},
    {"class": "books", "percent": "5.5"},
    {"class": "books", "percent": "6", "starts_at": "2027-07-01T00:00:00Z"}
  ]
}
```

```json
{"version": "2"}
```

| Error | When |
|---|---|
| 422 `country`: `unknown` | Not a country of ISO 3166 |
| 422 `rates`: `invalid`, `required` | Not 1 to 100. No rate for `standard` without a start |
| 422 `rates[0].class`: `invalid` | Not 1 to 40 lowercase letters, digits or underscores |
| 422 `rates[0].percent`: `invalid` | Not 0 to 100, or more than 4 decimals |
| 422 `rates[0].starts_at`: `invalid`, `repeated` | Before 1970 or after 2200. The same class and start twice |
| 404, 409 | A version, but no rates. No version although there are rates, or changed since they were read |

`GET /v1/admin/tax/countries/FR` gives `{"country": "FR", "version": "2", "rates": [...]}`, sorted by class and start. `GET /v1/admin/tax/countries` is a list with `limit` and `after`.

## Settings of a market

`PUT /v1/admin/tax/markets/1` with `{"version": "1", "prices_include_tax": true, "shipping_class": "standard"}`. Without `shipping_class`, shipping goes with the goods. The
answer is `{"version": "2"}`. `GET` gives all fields.

| Error | When |
|---|---|
| 422 `market`: `unknown` | |
| 422 `shipping_class`: `unknown` | Not `standard`, and no country has it |
| 404, 409 | As above |

## Classes of products

`PUT /v1/admin/tax/products` with `{"class": "books", "products": ["7", "8"]}`, up to 1,000. The answer is how many have changed, such as `{"changed": 2}`. The class `standard` takes another one away.

| Error | When |
|---|---|
| 422 `class`: `unknown` | Not `standard`, and no country has it |
| 422 `products`: `invalid`, `unknown` | Not 1 to 1,000, or one does not exist |

`GET /v1/admin/tax/products?products=7,8` gives `{"products": [{"product": "7", "class": "books"}]}`. Those that are standard are left out.

## Try it

`GET /v1/admin/tax/markets/1/tax?lines=11:2,12:1&country=FR&shipping=4.90&at=2027-07-01T00:00:00Z`

`shipping` and `at` are optional.

```json
{
  "prices_include_tax": true,
  "lines": [
    {"variant": "11", "percent": "20", "net": {"amount": "20.00", "currency": "EUR"}, "tax": {"amount": "4.00", "currency": "EUR"}, "gross": {"amount": "24.00", "currency": "EUR"}}
  ],
  "shipping": {"net": {}, "tax": {}, "gross": {}},
  "rates": [{"percent": "20", "net": {}, "tax": {}, "gross": {}}],
  "net": {}, "tax": {}, "gross": {}
}
```

- `net` is without tax, and `gross` with it. The buyer pays `gross`. All of them are amounts as in the first line.
- `shipping` is `null` without shipping.
- `rates` begins with the highest.
- A variant without a price counts as EUR 0.00 here. It cannot be sold.

| Error | When |
|---|---|
| 422 `lines`: `required`, `invalid`, `too_many`, `repeated`, `unknown`, `too_large` | As for shipping rates |
| 422 `country`: `no_tax_rates` | Nobody has set the rates of this country |
| 422 `market`: `no_tax_settings` | Nobody has set whether the prices include tax |
| 422 `shipping`: `invalid`; `at`: `past` | |
| 404 | Unknown market |
| 503 | A replacement did not answer within 5 seconds |
