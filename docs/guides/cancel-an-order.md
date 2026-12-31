# Cancel an order

This guide is for staff who cancel orders, and for people who build a storefront. Cancelling frees the goods and codes at once, and gives the money back.

**It cannot be undone.** The buyer can order again.

**In the [admin](run-the-admin.md)**, open the order and choose "Cancel the order". It says afterwards if you must give money back yourself.

## As staff

**1. Look whether somebody is packing it.** If a parcel has left, the shop refuses. Wait until it is back, and [mark it](send-parcels.md#a-parcel-comes-back).

**2. Cancel.** The key needs `sales.cancel`:

```bash
curl -X POST http://127.0.0.1:4000/v1/admin/sales/orders/12/cancel \
  -H "Authorization: Bearer $KEY" -H "Idempotency-Key: cancel-12" -H "Content-Type: application/json" \
  -d '{"reason": "not_available"}'
```

| `reason` | When |
|---|---|
| `cancelled_by_buyer` | The buyer has asked for it |
| `not_available` | The shop does not have the goods |
| `not_accepted` | Nobody has accepted the parcel |
| `other` | Everything else |

The buyer can see the reason.

**3. Look at `money` in the answer:**

| `money` | What to do |
|---|---|
| `nothing` | Nothing. There is no money to give back |
| `goes_back` | Nothing. A worker gives it back a moment later |
| `by_hand` | Send the money back yourself, see below |
| `not_known` | Nothing. The provider has not answered yet. If it takes the money after all, the shop gives it back |

Everything goes back, also the costs of shipping, but not what was refunded before.

## Money that is not back yet

Look at this list every day. It has each cancelled payment until all of its money is back, the oldest first. The key needs `payment.view`:

```bash
curl -H "Authorization: Bearer $KEY" http://127.0.0.1:4000/v1/admin/payment/owed-payments
```

`purpose` names the order, such as `sales.order/12`. `money` has the amounts, see [Refund a payment](refund-a-payment.md).

| What you see | What to do |
|---|---|
| `refunding` is above zero, or a move is `new`, `sent` or `waiting` | Wait. If it takes days, see [Refund a payment](refund-a-payment.md#if-it-does-not-work) |
| `refundable` is above zero, for a bank transfer or cash | Send the money back, then [enter it](refund-a-payment.md#money-that-you-give-back-by-hand) |
| `refundable` is above zero, and a refund was `refused` | Ask the provider why, then [refund](refund-a-payment.md#give-money-back) again |
| `refundable` is above zero, and there is no refund | The provider cannot refund. Do it on its website, then enter it as a refund with a `reference` |
| `held` is above zero | The provider did not let the money go. Try again, see below |
| The payment is `sent` or `waiting` | Wait. The shop asks the provider for about 40 days |

To let held money go again, with a key that has `payment.refund`:

```bash
curl -X POST http://127.0.0.1:4000/v1/admin/payment/payments/12/release \
  -H "Authorization: Bearer $KEY" -H "Idempotency-Key: release-12" -H "Content-Type: application/json" -d '{}'
```

## As a buyer

A guest can cancel an own order while it is `pending`, for example before a bank transfer:

```bash
curl -X POST http://127.0.0.1:4000/v1/sales/my-orders/K7M-2QX-94T/cancel \
  -H "Visitor: $GUEST" -H "Idempotency-Key: cancel-1" -H "Content-Type: application/json" -d '{}'
```

A `confirmed` order gives a 409, because the parcel may be on its way. Show the guest how to reach the shop.

## If it does not work

| Answer | What it means |
|---|---|
| 409 `this order is cancelled already` | Somebody was faster. Nothing has changed |
| 409 `this order is confirmed already, so ask the shop to cancel it` | Only staff can cancel it |
| 422 `order` `parcel_away` | A parcel has left. [Mark it as back](send-parcels.md#a-parcel-comes-back) first |
| 404 | There is no such order, or it belongs to another guest |

The buyer also gets a [credit note](send-invoices.md) by itself.

## For modules

To refuse in some cases, add a [check](add-a-hook.md) at `sales::api::BEFORE_CANCEL`.

Follow `sales.order` in the change log. `cancelled` can come after `confirmed`, and is always the last.

If your module starts payments itself, call `payment::api::cancel(tx, payment)` when it does not need them any more, in the same command.
