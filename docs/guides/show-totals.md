# Show what a cart costs

This guide is for developers of clients. It begins where [Build a cart](build-a-cart.md) ends: the guest has a cart, and wants to know what
everything costs.

The shop needs [prices](set-prices.md), [shipping methods](offer-shipping.md) and [tax rates](charge-tax.md).

Send the same header `Visitor` as for the cart. It connects the choices with the cart.

**1. Say where the goods go.** The country and the postcode are enough for now:

```bash
curl -X PUT http://127.0.0.1:4000/v1/checkout/channels/eu_web/address \
  -H "Visitor: $GUEST" -H "Idempotency-Key: address-1" -H "Content-Type: application/json" \
  -d '{"country": "FR", "postcode": "75001"}'
```

**2. Read the totals:**

```bash
curl -H "Visitor: $GUEST" http://127.0.0.1:4000/v1/checkout/channels/eu_web
```

`shipping_methods` has what the guest can choose, the cheapest first.

**3. Save the choice** with the `code` of a method, and read again:

```bash
curl -X PUT http://127.0.0.1:4000/v1/checkout/channels/eu_web/shipping_method \
  -H "Visitor: $GUEST" -H "Idempotency-Key: method-1" -H "Content-Type: application/json" \
  -d '{"method": "standard"}'
```

Now `total` has what the guest pays.

**4. Enter coupon codes.** Always send all of them. An empty list takes them away:

```bash
curl -X PUT http://127.0.0.1:4000/v1/checkout/channels/eu_web/codes \
  -H "Visitor: $GUEST" -H "Idempotency-Key: codes-1" -H "Content-Type: application/json" \
  -d '{"codes": ["EARLY"]}'
```

A code that does not count is saved too. Look at its `reason` in the totals, and show it next to the code.

## What to show

| Line | Field |
|---|---|
| Goods | `goods` |
| Discounts | each of `discounts`, with its `name` |
| Shipping | `shipping`. If it is `null`, show "plus shipping", or nothing if `shipping_needed` is `false` |
| Tax | `tax`, as "including tax" if `prices_include_tax` is `true`, and otherwise as a line of the sum |
| To pay | `total`. If it is `null`, do not calculate one yourself |

## What is missing

An order is possible when `missing` is empty:

| Word | What to do |
|---|---|
| `no_lines` | Show the empty cart |
| `lines` | Mark the lines with a `problem`, and offer to change or remove them |
| `address` | Ask for the country |
| `postcode` | Ask for the postcode |
| `no_shipping` | Say that nothing is sent to this address |
| `shipping_method` | Let the guest choose. The old choice may not fit the new address |
| `tax` | Say that an order is not possible now. The shop must [set its tax rates](charge-tax.md) |

All fields and errors are in the [contract](../../specs/043-cart-totals/contracts/http.md).

## Good to know

- **Read again after each change** of the cart or a choice. Prices, discounts and stock are always those of now.
- With 503, a company for shipping or tax did not answer. Try again after a moment. The cart itself can still be read.
- Guests see the names of promotions and shipping methods, so staff should write them for guests.
- Nothing is reserved, and a code is not used yet. Both happen with the order.
- Choices that nobody has changed for 90 days are deleted. `DELETE` on `/v1/checkout/channels/eu_web` forgets them at once.

The next step is to [place an order](place-an-order.md).

## For modules

```rust
let totals = checkout::api::totals(&database, &caller, channel).await?;
if totals.missing.is_empty() {
    // totals.total is what the buyer pays
}
```

Ask before a transaction begins, because companies for shipping and tax can take seconds.
