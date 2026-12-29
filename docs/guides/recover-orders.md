# Recover stuck orders

This guide is for operators and staff. An order is **stuck** if it is still `pending` one hour after it was placed, or one
hour after the last day of its [bank transfer](pay-later.md).

Most of them need nothing. The shop looks at each pending order after an hour, and then about every hour for 40 days. As soon as the provider gives a
result, the order is confirmed or cancelled. This needs a program with the role `worker` or `all`.

## See stuck orders

With a key that has `sales.view`, the oldest first:

```bash
curl -H "Authorization: Bearer $KEY" http://127.0.0.1:4000/v1/admin/sales/stuck-orders
```

`payment_now` shows what is known about the payment:

| `state` | What it means | What to do |
|---|---|---|
| `new`, `sent` | The provider does not answer, or its answer is wrong | Read the log, and look at the payment on the website of the provider |
| `waiting` | The buyer has not confirmed it, or the provider needs more time | Wait |
| `approved`, `declined` | The result is there, but the order could not be finished | Read the log, repair the problem, and try again |

More about payments is in [Take payments](take-payments.md#if-a-payment-stays-open).

## Try again at once

After a repair, nobody has to wait for an hour. The key needs `sales.edit`:

```bash
curl -X POST http://127.0.0.1:4000/v1/admin/sales/orders/12/recover \
  -H "Authorization: Bearer $KEY" -H "Idempotency-Key: recover-12-1" -H "Content-Type: application/json" -d '{}'
```

The answer has the state of the order now. `pending` means that there is still no result. Use a new key for each try.

To try all of them again: `ecomminux jobs retry --kind sales.watch` starts those that were given up after 40 days.

## Good to know

- **The shop never cancels an order with a card because it is old.** The buyer may have paid, and only the provider knows it. A bank transfer has a last day.
- The goods of a pending order stay reserved. If you need them, [cancel the order](cancel-an-order.md). Money that comes later goes back by itself.
- Trying again is always safe. Nobody pays twice, and an order is finished only once.
