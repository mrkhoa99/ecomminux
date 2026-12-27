# Place an order

This guide is for developers of clients. It begins where [Show what a cart costs](show-totals.md) ends: the guest has seen the total, and
wants to buy.

The market needs a [payment method](take-payments.md).

Send the same header `Visitor` as for the cart.

**1. Get a token for the payment.** The page of the provider gives it, so card numbers never reach the shop. The test provider takes the text
`approve`.

**2. Order**, with the total that the guest has seen:

```bash
curl -X POST http://127.0.0.1:4000/v1/order/channels/1/orders \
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

**3. Show the order** with its number:

```bash
curl -H "Visitor: $GUEST" http://127.0.0.1:4000/v1/order/orders/K7M-2QX-94T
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

All fields and errors are in the [contract](../../specs/045-place-order/contracts/http.md).

## For staff

A key with `order.view` reads all orders, the newest first:

```bash
curl -H "Authorization: Bearer $KEY" http://127.0.0.1:4000/v1/order/purchases
```

`/v1/order/purchases/1` has everything about one of them.

## Good to know

- An order is `pending`. What follows from the payment comes with a later version. Until then, the goods stay reserved.
- The provider is asked about one minute after the order.
- An order keeps its names and prices, whatever happens to the products.
- Only the guest who has ordered can read an order by its number. The number alone opens nothing.

## For modules

Follow `order.order` in the change log, and read the order with `order::api::order(&database, id)`. It has a name and an address, so check
`order::api::VIEW` before you show it to somebody.
