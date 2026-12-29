# Pay at the door or with a bank transfer

This guide is for people who set up a shop, and for staff who look after the money. No company tells the shop that such a payment is there, so staff do.

| | Cash on delivery (COD) | Bank transfer |
|---|---|---|
| After ordering | The order is `confirmed`: send the goods | The order is `pending`, and its goods are reserved |
| The money is there | The payment is `received`, the order stays `confirmed` | The order is `confirmed`: send the goods |
| The money does not come | The parcel comes back: [cancel the order](cancel-an-order.md) | The order is `cancelled` after its time, and the goods are free again |

**`confirmed` means that you can send the goods. It does not mean that the buyer has paid.**

## Offer them

With a key that has `payment.edit`. This replaces all methods of the market, so name the others too:

```bash
curl -X PUT http://127.0.0.1:4000/v1/admin/payment/markets/2 \
  -H "Authorization: Bearer $KEY" -H "Idempotency-Key: methods-2" -H "Content-Type: application/json" \
  -d '{"methods": [
    {"provider": "cash_on_delivery", "name": "Pay at the door", "instructions": "Please have the exact amount ready."},
    {"provider": "bank_transfer", "name": "Bank transfer", "instructions": "IBAN FR00 1234, Example Shop", "days": 10}
  ]}'
```

If the market has methods already, send its `version` too.

- `instructions` is what the buyer sees after ordering. A transfer needs it.
- `days` is how long a transfer may take: 1 to 90, or 7 without it. Remember weekends, and that somebody must look at the account in time.
- COD is refused for a cart with something that nobody brings to the door, such as a gift card.

## Order

As in [Place an order](place-an-order.md), but without a token: `"payment": {"provider": "bank_transfer"}`. The guest reads the own order, and `to_pay` says how
much, where and until when. Ask the guest to write the order number into the transfer.

## Mark the money as received

**1. Look who has not paid**, the oldest first. The key needs `sales.view`:

```bash
curl -H "Authorization: Bearer $KEY" http://127.0.0.1:4000/v1/admin/sales/unpaid-orders
```

**2. Mark it**, with the `id` of `payment_now` and the amount that has arrived. The key needs `payment.receive`:

```bash
curl -X POST http://127.0.0.1:4000/v1/admin/payment/payments/7/receive \
  -H "Authorization: Bearer $KEY" -H "Idempotency-Key: receive-7" -H "Content-Type: application/json" \
  -d '{"amount": {"amount": "35.00", "currency": "EUR"}, "reference": "2027-01-03 No. 118"}'
```

`reference` is where to find it in the account. The shop refuses the same one for a second transfer, so one line of the account cannot pay two orders. The
[audit record](read-the-audit-record.md) keeps who has marked it. A worker confirms the order a moment later.

## If something is wrong

| Answer | What to do |
|---|---|
| 422 `amount` `wrong` | The buyer has sent too little or too much. Talk to the buyer. Do not mark it before the amount is right |
| 422 `reference` `taken` | This line of the account has paid another order. Look again |
| 409 `the time for this payment is over` | The order is cancelled. Send the money back, or let the buyer order again |
| 409 `this payment is cancelled, so send the money back` | The order was cancelled before the money came. Send it back |
| 409 `this payment is received already` | Nothing. Somebody was faster |

**Marking cannot be undone here**, so look twice. If you give money back, enter it as a [refund](refund-a-payment.md#money-that-you-give-back-by-hand).

## Good to know

- A transfer is not in the list of [stuck orders](recover-orders.md) before its time is over.
- If you change the bank account, older orders still show the old one. Keep it open until they are finished.
- The end of the time needs a program with the role `worker` or `all`.
- A module can add its own way to pay later, such as a check: see `later` in [Add a payment provider](add-a-payment-provider.md#payments-that-come-later).
