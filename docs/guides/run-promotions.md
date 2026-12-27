# Run promotions

A **promotion** takes money off a cart, such as "10% off all shirts" or "buy 2, get 1 free". This guide is for developers of clients, and of modules that need the discounts of a cart.

For another price of a variant, use a [price list](set-prices.md#price-lists). Buyers then see it on the product page too. They see a promotion only in the cart.

You need a key with the permissions `promotion.view` and `promotion.edit`, see [Control access](control-access.md).

**1. Add a promotion.** This one takes 10% off everything in the category 5, at most EUR 50, if those products cost EUR 100 or more:

```bash
curl -X POST http://127.0.0.1:4000/v1/promotion/promotions \
  -H "Authorization: Bearer $KEY" -H "Idempotency-Key: promotion-1" -H "Content-Type: application/json" \
  -d '{"market": "1", "name": "Shirts", "starts_at": "2027-01-08T00:00:00Z", "ends_at": "2027-01-15T00:00:00Z",
       "percent": "10", "categories": ["5"], "minimum": {"amount": "100.00", "currency": "EUR"},
       "most": {"amount": "50.00", "currency": "EUR"}}'
```

Send exactly one of these:

| Fields | Meaning |
|---|---|
| `percent` | `10` is 10% off |
| `amount` | an amount off, but never more than the products cost |
| `buy` and `free` | `2` and `1` are "buy 2, get 1 free". The cheapest pieces are free |

**2. Try it before it starts**, with a variant, a quantity and a time:

```bash
curl -H "Authorization: Bearer $KEY" \
  "http://127.0.0.1:4000/v1/promotion/markets/1/discounts?lines=11:2,12:1&at=2027-01-09T12:00:00Z"
```

`discounts` has each promotion that counts, with its part on each line. `others` has those that run but do not count, and why.

**3. Change it** with `PUT /v1/promotion/promotions/{id}`. Send all fields that it should have, and the `version` that you have read. A field that is missing is taken away. A change counts at once.

## Several promotions

A promotion counts alone, unless it has `"combines": true`. The buyer gets whichever takes off more:

- all promotions with `combines` together, or
- the best one without it.

Together, free pieces come first, then percentages, then amounts. Each one sees what is left after those before it.

## Good to know

- Without `starts_at`, a promotion is a draft. To end one now, set `ends_at` to this moment.
- `minimum` looks only at the products of the promotion, and at their prices before any discount.
- A category counts with everything inside it. If it is deleted, the promotion does not count for its products any more.
- A promotion without products and categories is for the whole market.

## In a module

```rust
let cart = promotion::api::discounts(&database, market, &[(variant, 2)], None).await?;
let to_pay = cart.total.subtract(cart.discount)?;
```

A line whose `total` is `None` has no price, and cannot be sold. Never treat it as free.

All fields and errors are in the [contract](../../specs/035-promotion-rules/contracts/http.md).
