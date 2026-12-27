# HTTP Contract: Cart lines

The general rules are in the [HTTP API rules](../../008-http-api-rules/spec.md). No permission is needed. Guests send the header `Visitor`, and get the cart of this visitor. Apps and agents with a key have their own.

All addresses begin with `/v1/cart/channels/{channel}`. A closed channel answers 404.

## Changes

| Request | Body | |
|---|---|---|
| `POST /lines` | `{"variant": "11", "quantity": 2}` | adds pieces |
| `PUT /lines/{variant}` | `{"quantity": 3}` | sets the pieces of a line |
| `DELETE /lines/{variant}` | | removes a line, if it is there |
| `DELETE /lines` | | empties the cart |

The answer is always `{"lines": 2, "pieces": 5}`.

`DELETE` needs the body `{}`, as every change.

## Reading

`GET /v1/cart/channels/{channel}` also answers if there is no cart yet, with no lines:

```json
{
  "lines": [
    {
      "variant": "11", "product": "4", "sku": "TS-S", "quantity": 3,
      "price": {"amount": "19.90", "currency": "EUR"}, "total": {"amount": "59.70", "currency": "EUR"},
      "problem": null, "available": null
    },
    {
      "variant": "12", "product": "5", "sku": "MUG", "quantity": 5,
      "price": {"amount": "8.00", "currency": "EUR"}, "total": {"amount": "40.00", "currency": "EUR"},
      "problem": "not_enough", "available": 1
    }
  ]
}
```

| `problem` | Meaning |
|---|---|
| `null` | It can be bought now |
| `not_for_sale` | The channel does not offer it now. It has no product, SKU or price |
| `no_price` | Nobody has set a price |
| `not_enough` | Only `available` pieces are left |

## Errors

| Error | When |
|---|---|
| 422 `variant`: `unknown` | The channel does not offer it |
| 422 `quantity`: `invalid` | Not 1 to 100,000 |
| 422 `quantity`: `too_large` | More than 100,000 together with what is in the cart |
| 422 `lines`: `too_many` | It would be the 101st line |
| 422 with a code of a module | A rule of the shop refuses it |
| 404 | Unknown or closed channel, or `PUT` for a line that is not there |

## For modules

```rust
pub const BEFORE_CHANGE_LINE: CheckPlace<LineChange>; // channel, market, variant, quantity
pub async fn lock_cart(tx, channel) -> Option<LockedCart>; // id and lines of the caller, for an order
tx.run(&EmptyCart { channel }).await?;
```
