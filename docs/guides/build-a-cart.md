# Build a cart

A **cart** has what a buyer wants to order in one channel. This guide is for developers of clients, and of modules that work with carts.

A line of a cart is a wish, not a promise. Prices and stock change while a cart waits, so each look says what counts now.

**1. Get a text for the guest**, once, and keep it like a password:

```bash
curl -X POST http://127.0.0.1:4000/v1/kernel/visitors
```

Send it as the header `Visitor` with every request of this guest. The cart belongs to it, so there is no cart number.

**2. Add a variant.** The answer has what a cart symbol needs, such as `{"lines": 1, "pieces": 2}`:

```bash
curl -X POST http://127.0.0.1:4000/v1/cart/channels/eu_web/lines \
  -H "Visitor: $GUEST" -H "Idempotency-Key: add-1" -H "Content-Type: application/json" \
  -d '{"variant": "11", "quantity": 2}'
```

A variant that is in the cart already gets more pieces.

**3. Show the cart:**

```bash
curl -H "Visitor: $GUEST" http://127.0.0.1:4000/v1/cart/channels/eu_web
```

Each line has its `price` and `total` of now. Look at `problem` in each line:

| `problem` | What to show |
|---|---|
| `null` | It can be bought |
| `not_enough` | "Only 3 left", with the number from `available` |
| `no_price`, `not_for_sale` | "Not available any more" |

**4. Change or remove a line:**

```bash
curl -X PUT http://127.0.0.1:4000/v1/cart/channels/eu_web/lines/11 \
  -H "Visitor: $GUEST" -H "Idempotency-Key: set-1" -H "Content-Type: application/json" -d '{"quantity": 3}'
curl -X DELETE http://127.0.0.1:4000/v1/cart/channels/eu_web/lines/11 \
  -H "Visitor: $GUEST" -H "Idempotency-Key: remove-1" -H "Content-Type: application/json" -d '{}'
```

`DELETE` on `/v1/cart/channels/eu_web/lines` empties the cart. If a line is gone because another tab has removed it, `PUT` answers 404. Read the cart again.

All requests and errors are in the [contract](../../specs/039-cart-lines/contracts/http.md).

## Good to know

- **A customer who is signed in** sends a session instead of `Visitor`, and has the same cart on each device.
  The cart of a guest [comes along](sign-in-customers.md#the-cart-of-a-guest) when they sign in.
- **A website with its own server** sends the header `Visitor` of each guest, and no access key. With a key, the cart is the one of the app, and all guests would share it.
- **A cart reserves nothing.** Two guests can have the last piece in their carts. The first order gets it.
- Discounts, shipping, tax and the sum are in the [totals](show-totals.md).
- A cart that nobody has changed for 90 days is deleted.

## Add a rule

A module can refuse a new or larger line at `cart.before_change_line`, see [Add a hook](add-a-hook.md):

```rust
async fn at_most_two(mut check: Checking<'_, LineChange>) -> Result<(), CommandError> {
    if check.input.quantity > 2 {
        check.refuse("quantity", "two_for_each", "Two for each buyer");
    }
    Ok(())
}
```

Fewer pieces and removing are always allowed. A cart can be older than the rule, so the order must check it too.

## Take the lines for an order

```rust
let cart = cart::api::lock_cart(tx, channel).await?;
// ... save the order with cart.lines ...
tx.run(&EmptyCart { channel }).await?;
```

Nobody can change the cart in between. It is the cart of whoever runs the command.
