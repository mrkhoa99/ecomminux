# HTTP Contract: Cart totals

The general rules are in the [HTTP API rules](../../008-http-api-rules/spec.md). No permission is needed. Guests send the header `Visitor`, as for the [cart](../../039-cart-lines/contracts/http.md).

All addresses begin with `/v1/checkout/channels/{channel}`. A closed channel answers 404.

## Choices

| Request | Body |
|---|---|
| `PUT /address` | `{"country": "FR", "postcode": "75001"}` |
| `PUT /shipping_method` | `{"method": "standard"}`. Without `method`, none is chosen |
| `PUT /codes` | `{"codes": ["early"]}`, all codes together. An empty list takes them away |
| `DELETE` | forgets all of them. The cart stays |

The answer is always `{"changed": true}`, or `false` if it was so before.

| Error | When |
|---|---|
| 422 `country`: `unknown` | The market does not sell to this country |
| 422 `postcode`: `invalid` | Not up to 12 letters and digits. Spaces and hyphens are allowed |
| 422 `method`: `invalid` | Not a code of a method |
| 422 `codes`: `too_many`, `repeated`, `invalid` | More than 10, one twice, or an empty one |
| 422 `codes[0]`: `invalid` | Not 3 to 50 letters, digits, hyphens or underscores |

Unknown codes and methods are saved. Reading says what is wrong.

## Reading

`GET /v1/checkout/channels/{channel}`

```json
{
  "lines": [
    {
      "variant": "11", "product": "4", "sku": "TS-S", "quantity": 2, "problem": null, "available": null,
      "total": {"amount": "100.00", "currency": "EUR"},
      "discount": {"amount": "10.00", "currency": "EUR"},
      "tax": {"amount": "15.00", "currency": "EUR"}
    }
  ],
  "discounts": [{"name": "Early", "code": "EARLY", "amount": {"amount": "10.00", "currency": "EUR"}}],
  "codes": [{"code": "EARLY", "reason": null}],
  "address": {"country": "FR", "postcode": "75001"},
  "shipping_needed": true,
  "shipping_methods": [{"code": "standard", "name": "Standard", "price": {"amount": "5.00", "currency": "EUR"}}],
  "shipping_method": "standard",
  "goods": {"amount": "100.00", "currency": "EUR"},
  "discount": {"amount": "10.00", "currency": "EUR"},
  "shipping": {"amount": "5.00", "currency": "EUR"},
  "tax": {"amount": "15.83", "currency": "EUR"},
  "total": {"amount": "95.00", "currency": "EUR"},
  "prices_include_tax": true,
  "taxes": [{"percent": "20", "net": {}, "tax": {}, "gross": {}}],
  "missing": []
}
```

- The buyer pays `total`. It is `goods` less `discount` plus `shipping`, and plus `tax` if `prices_include_tax` is `false`.
- An order is possible if `missing` is empty. The words are in the [data model](../data-model.md#what-is-missing).
- `shipping`, `tax`, `total`, `prices_include_tax` and the `tax` of the lines are `null` until everything is known. `taxes` is empty then.
- `shipping_needed` is `null` without an address. If it is `false`, `shipping` is `null` too.
- `problem` and `available` are as in the cart. A line with `not_enough` is in the sums. One with `not_for_sale` or `no_price` is not, and has no amounts.
- `address` and `shipping_method` are what the buyer has entered.
- The `reason` of a code is as for [coupon codes](../../036-coupon-codes/data-model.md#why-a-code-does-not-count).

| Error | When |
|---|---|
| 422 `lines`: `too_large` | The sum does not fit |
| 503 | A company for shipping or tax did not answer in time. Try again |

## For modules

```rust
pub async fn totals(database, caller, channel) -> Totals;
pub struct ForgetChoices { pub channel: i64 }
```
