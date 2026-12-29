# HTTP Contract: Prices in the index

## `GET /v1/search/products`

New in the [list](../../027-search-filters/contracts/http.md):

```http
GET /v1/search/products?channel=eu_web&category=5&price=10..20&sort=lowest_price
```

```json
{"items": [{"id": "9", "name": "Mug", "image": null, "price": {"amount": "12.00", "currency": "EUR"}, "price_varies": true}], "next": null}
```

- `price` is the lowest price for one piece among the variants for sale, in the market of the channel. It is `null` if there is none, and then nobody can buy the product.
- `price_varies` says that another variant costs more: write "from EUR 12.00".

| Field | Meaning |
|---|---|
| `price` | `10..20`, `10..`, `..20` or `10`, in the currency of the market. Both ends belong to it. One variant must have this price and all options and attributes of the other filters |
| `sort` | also `lowest_price` and `highest_price`, both by `price` in the answer. Products without a price come last |

Error: 422 `price`: `invalid`.

## `GET /v1/search/filters`

It has the field `price` too. The answer has:

```json
{"price": {"products": 12, "from": {"amount": "9.00", "currency": "EUR"}, "to": {"amount": "120.00", "currency": "EUR"}}}
```

This is without the price filter itself, but with all others. It is `null` if no product has a price.

## In `pricing::api`

```rust
/// What each variant costs in each market from now on, for one piece.
// Since P3 this is `price_offers(db, variants)`, and `periods(hooks)` of its result.
pub async fn price_periods(db, variants: &[i64]) -> HashMap<(i64, i64), Vec<PricePeriod>>;

/// The variants whose price may be another one after these changes.
pub async fn price_changes(db: &PgPool, changes: &[Change]) -> Vec<i64>;
```
