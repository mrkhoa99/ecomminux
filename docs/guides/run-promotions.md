# Run promotions

A **promotion** takes money off a cart, such as "10% off all shirts" or "buy 2, get 1 free". This guide is for developers of clients, and of modules that need the discounts of a cart.

For another price of a variant, use a [price list](set-prices.md#price-lists). Buyers then see it on the product page too. They see a promotion only in the cart.

You need a key with the permissions `promotion.view` and `promotion.edit`, see [Control access](control-access.md).

**1. Add a promotion.** This one takes 10% off everything in the category 5, at most EUR 50, if those products cost EUR 100 or more:

```bash
curl -X POST http://127.0.0.1:4000/v1/admin/promotion/promotions \
  -H "Authorization: Bearer $KEY" -H "Idempotency-Key: promotion-1" -H "Content-Type: application/json" \
  -d '{"market": "2", "name": "Shirts", "starts_at": "2027-01-08T00:00:00Z", "ends_at": "2027-01-15T00:00:00Z",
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
  "http://127.0.0.1:4000/v1/admin/promotion/markets/2/discounts?lines=11:2,12:1&at=2027-01-09T12:00:00Z"
```

`discounts` has each promotion that counts, with its part on each line. `others` has those that run but do not count, and why.

**3. Change it** with `PUT /v1/admin/promotion/promotions/{id}`. Send all fields that it should have, and the `version` that you have read. A field that is missing is taken away. A change counts at once.

## Several promotions

A promotion counts alone, unless it has `"combines": true`. The buyer gets whichever takes off more:

- all promotions with `combines` together, or
- the best one without it.

Together, free pieces come first, then percentages, then amounts. Each one sees what is left after those before it.

## Coupon codes

A promotion can count only for buyers who enter a **code**.

**1. Add a promotion** with `"needs_code": true`. This never changes. The promotion does not count for anybody until it has a code.

**2. Add codes.** This one is for the first 100 orders:

```bash
curl -X POST http://127.0.0.1:4000/v1/admin/promotion/promotions/2/coupons \
  -H "Authorization: Bearer $KEY" -H "Idempotency-Key: codes-1" -H "Content-Type: application/json" \
  -d '{"codes": ["EARLY"], "uses": 100}'
```

For a code per person, send up to 1,000 codes with `"uses": 1`. Make them long and random, such as `K7QX-2MWP-9TRD`, so that nobody can guess them.

**3. Try a cart** with `&codes=early`. `codes` in the answer says for each whether it counts, or why not.

**4. See the uses** with `GET /v1/admin/promotion/promotions/2/coupons`. To change the limit or stop a code, use `PUT /v1/admin/promotion/coupons/{id}` with the `version`, `uses` and `stopped`.
Without `uses`, the code has no limit any more.

## Good to know

- Without `starts_at`, a promotion is a draft. To end one now, set `ends_at` to this moment.
- `minimum` looks only at the products of the promotion, and at their prices before any discount.
- A category counts with everything inside it. If it is deleted, the promotion does not count for its products any more.
- A promotion without products and categories is for the whole market.

## In a module

```rust
let cart = promotion::api::discounts(&database, market, &[(variant, 2)], &["early"], None).await?;
let to_pay = cart.total.subtract(cart.discount)?;
```

A line whose `total` is `None` has no price, and cannot be sold. Never treat it as free.

This does not use the code. Do that inside the command that saves the order:

```rust
let coupons = cart.discounts.iter().filter_map(|discount| discount.coupon).collect();
tx.run(&UseCoupons { order, coupons }).await?;
```

- If a code is used up in the meantime, the whole order fails with 422. Calculate the cart again, and show the buyer the new total.
- If the order is not saved, the code is not used.
- Run it late in the command. Other orders with the same code wait until yours is saved.
- When an order is cancelled, run `GiveBackCoupons { order }`.

All fields and errors are in the contracts of [promotions](../../specs/035-promotion-rules/contracts/http.md) and [codes](../../specs/036-coupon-codes/contracts/http.md).
