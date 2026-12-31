# Place an order

This guide is for developers of clients. It begins where [Show what a cart costs](show-totals.md) ends: the guest has seen the total, and
wants to buy.

The market needs a [payment method](take-payments.md).

Send the same header `Visitor` as for the cart.

**1. Get a token for the payment.** The page of the provider gives it, so card numbers never reach the shop. The test provider takes the text
`approve`.

For [cash on delivery or a bank transfer](pay-later.md), there is no token.

**2. Order**, with the total that the guest has seen:

```bash
curl -X POST http://127.0.0.1:4000/v1/sales/channels/eu_web/orders \
  -H "Visitor: $GUEST" -H "Idempotency-Key: order-1" -H "Content-Type: application/json" \
  -d '{
    "total": {"amount": "35.00", "currency": "EUR"},
    "email": "ada@example.com", "name": "Ada Example", "street": "1 Long Road", "city": "Paris",
    "payment": {"provider": "test", "token": "approve"}
  }'
```

```json
{"id": "1", "number": "K7M-2QX-94T"}
```

The country, the postcode, the shipping method and the codes are those that the guest has chosen before. The cart is empty now, the goods are
reserved, and the payment has started.

**3. Ask for the payment**, and show the guest how it ended. This takes as long as the provider needs, up to 20 seconds:

```bash
curl -X POST http://127.0.0.1:4000/v1/sales/my-orders/K7M-2QX-94T/payment \
  -H "Visitor: $GUEST" -H "Idempotency-Key: payment-1" -H "Content-Type: application/json" -d '{}'
```

```json
{"id": "1", "number": "K7M-2QX-94T", "state": "confirmed", "reason": null, "url": null, "to_pay": null}
```

| `state` | What to do |
|---|---|
| `confirmed` | Thank the guest |
| `cancelled` | Say why, see `reason`. The goods are free again. The guest fills the cart and orders again |
| `pending` with a `url` | Send the guest there to confirm the payment. Ask again when the guest is back |
| `pending` with `to_pay` | Show the bank account, the amount and the last day |
| `pending` without both | Ask again after some seconds |

Use a new key each time, because the same key gives the same answer. You can ask as often as you want: the guest never pays twice.

If the guest closes the page, the shop finishes the order by itself. This needs a program with the role `worker` or `all`.

**4. Show the order** with its number:

```bash
curl -H "Visitor: $GUEST" http://127.0.0.1:4000/v1/sales/my-orders/K7M-2QX-94T
```

## If the order is refused

Nothing is saved then: the cart is as before, and no money is taken.

| Answer | What to do |
|---|---|
| 422 `total` `changed` | Read the totals again, show the new one, and let the guest decide |
| 422 `cart` | The code is one of the words in [What is missing](show-totals.md#what-is-missing) |
| 422 `lines[0].quantity` `not_enough` | Somebody was faster. Show the cart again |
| 422 `codes` | A code was used up or stopped. Show the totals again |
| 422 `payment...` | Let the guest choose another way to pay |
| 409 | The cart has changed in another window. Show it again |
| 503, or no answer | **Send the same request with the same key again.** The guest never gets two orders |

Use a new key only for a new try with another input.

All fields and errors are in the contracts for [ordering](../../specs/045-place-order/contracts/http.md) and for
[the payment](../../specs/046-finish-order/contracts/http.md).

## For staff

A key with `sales.view` reads all orders, the newest first:

```bash
curl -H "Authorization: Bearer $KEY" http://127.0.0.1:4000/v1/admin/sales/orders
```

`/v1/admin/sales/orders/1` has everything about one of them. To look for orders, and to add them up, see [Find orders](find-orders.md).

`guest` is `1` if a guest has ordered, and `0` if it was a customer. Then `customer` has the number of the customer. For only one kind, add `?guest=1` or `?guest=0`.
`guest` is a number, while other flags such as `prices_include_tax` are `true` or `false`. It never changes, also if the guest registers later.

## Good to know

- An order that costs nothing is confirmed at once.
- If nobody asks for the payment, the shop asks the provider about one minute after the order.
- An order stays `pending`, and keeps its goods, until the provider gives a result. The shop never guesses.
- If there is no result for an hour, staff can see the order, see [Recover stuck orders](recover-orders.md).
- A confirmed order can still be [cancelled](cancel-an-order.md). A cancelled one never changes again. Try a declined payment with the token `decline`.
- An order keeps its names and prices, whatever happens to the products.
- It also keeps the facts of its total, see [Explain what an order cost](explain-an-order.md).
- Only the guest who has ordered can read an order by its number. The number alone opens nothing.

## For modules

Follow `sales.order` in the change log. After `created`, `confirmed` and `cancelled` come at most once each. Send goods only after
`confirmed`, and stop if `cancelled` comes after it. To send them, see [Send parcels](send-parcels.md).

Read the order with `sales::api::order(&database, id)`. It has a name and an address, so check
`sales::api::VIEW` before you show it to somebody.
