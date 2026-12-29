# Refund a payment

This guide is for staff who look after the money. It shows how to give a buyer money back, all or a part, and how to take money that is only held.

You need the `id` of the payment. An order has it in `payment_now`, see [Pay later](pay-later.md), and `/v1/admin/payment/payments` lists all.

## Give money back

**1. Look at the money.** The key needs `payment.view`:

```bash
curl -H "Authorization: Bearer $KEY" http://127.0.0.1:4000/v1/admin/payment/payments/1/money
```

| Field | Meaning |
|---|---|
| `held` | The provider holds it, and the shop can still take it |
| `taken` | The shop has or had it |
| `refunding` | On its way back, without a result yet |
| `refunded` | Given back |
| `refundable` | What you can still refund |
| `moves` | Every step, the newest first |

**2. Refund.** The key needs `payment.refund`:

```bash
curl -X POST http://127.0.0.1:4000/v1/admin/payment/payments/1/refunds \
  -H "Authorization: Bearer $KEY" -H "Idempotency-Key: refund-1" -H "Content-Type: application/json" \
  -d '{"amount": {"amount": "5.00", "currency": "EUR"}, "note": "One shirt came back"}'
```

The answer has the `id` of the refund. A worker asks the provider a moment later.

**3. Look again.** The refund is `done`.

You can refund several times, but never more than was taken. This is also true if two people do it at the same moment.

**A refund cannot be undone.** It also changes neither the order nor the stock. To end the whole order, [cancel it](cancel-an-order.md) instead.

## What the states mean

| State | Meaning |
|---|---|
| `new` | The provider was not asked yet |
| `sent` | The provider was asked, and the result is not known. **The money may be gone.** Do not refund it in another way |
| `waiting` | The provider needs more time |
| `done` | The provider has accepted it. The bank of the buyer can need some days |
| `refused` | No money has moved. You can try again |

## Money that you give back by hand

For cash on delivery and bank transfers, no company can send the money back. Do it yourself first, and then enter it in the same way. `reference` says where to find it:

```json
{"amount": {"amount": "5.00", "currency": "EUR"}, "reference": "2027-01-09 No. 12"}
```

It is `done` at once.

## Take money that is held

Some providers only hold the money when the buyer orders. The payment is `approved`, and `held` is above zero. The shop takes all of it before the first [parcel](send-parcels.md) or [download](sell-downloads.md). To take it earlier, or only a part, the key needs
`payment.capture`:

```bash
curl -X POST http://127.0.0.1:4000/v1/admin/payment/payments/2/capture \
  -H "Authorization: Bearer $KEY" -H "Idempotency-Key: capture-2" -H "Content-Type: application/json" \
  -d '{"amount": {"amount": "12.00", "currency": "EUR"}}'
```

- You can take a part, but **only once**. The rest stays with the buyer.
- Do not wait too long. Most banks let the money go after about a week, and the provider then refuses.
- To try it, use the provider `test_hold` in a [trial](take-payments.md).

## If it does not work

| Answer | What to do |
|---|---|
| 422 `amount` `too_much` | The message says how much is left |
| 409 `the shop has no money of this payment` | It is not paid, or only held |
| 409 `the shop cannot refund with this payment provider` | Refund on the website of the provider. For a cancelled order, enter it here afterwards |
| 409 `this payment is cancelled, so its money must not be taken` | The order is cancelled |
| 409 `no money of this payment is held` | It is taken already, or the provider takes it at once |

If a refund stays `sent` or `waiting`, the shop asks again for about a day and a half. After that, read the log, look at the website of the provider, and let the shop ask
again: `ecomminux jobs retry --kind payment.finish_move`.
