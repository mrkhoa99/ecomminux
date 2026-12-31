# Send parcels

This guide is for staff who pack and send orders, and for people who build a storefront. An order can leave in one parcel or in several.

**In the [admin](run-the-admin.md)**, "To send" lists the orders that wait. Open one, and choose "Send a parcel". The rest of this guide does the same with the API.

## Send an order

**1. See what waits**, the oldest order first. The key needs `fulfilment.view`:

```bash
curl -H "Authorization: Bearer $KEY" http://127.0.0.1:4000/v1/admin/fulfilment/open-orders
```

**2. See what to pack, and from where:**

```bash
curl -H "Authorization: Bearer $KEY" http://127.0.0.1:4000/v1/admin/fulfilment/orders/12/parcels
```

`to_send` has each variant with its location and pieces. `parcels` has what has left already.

**3. Send it** when the parcel leaves. The key needs `fulfilment.send`:

```bash
curl -X POST http://127.0.0.1:4000/v1/admin/fulfilment/orders/12/parcels \
  -H "Authorization: Bearer $KEY" -H "Idempotency-Key: parcel-12-1" -H "Content-Type: application/json" \
  -d '{"location": "1", "carrier": "DHL", "tracking": "JD0146"}'
```

This sends everything that the order still holds at the location. For a part, add `"lines": [{"variant": "7", "quantity": 2}]`. Send the rest later in the same way.

The stock goes down at once. `carrier` and `tracking` are optional, and the buyer sees them.

**If the money is only held, the shop takes all of it before the first parcel.** This can take some seconds. Without the money, there is no parcel.

## Correct the number

This replaces both fields:

```bash
curl -X PUT http://127.0.0.1:4000/v1/admin/fulfilment/parcels/3 \
  -H "Authorization: Bearer $KEY" -H "Idempotency-Key: edit-3-1" -H "Content-Type: application/json" \
  -d '{"carrier": "DHL", "tracking": "JD0147"}'
```

## A parcel comes back

```bash
curl -X POST http://127.0.0.1:4000/v1/admin/fulfilment/parcels/3/return \
  -H "Authorization: Bearer $KEY" -H "Idempotency-Key: return-3" -H "Content-Type: application/json" -d '{"restock": true}'
```

With `"restock": true`, all of its goods are on the shelf again. If something is damaged, send `false`, and [correct the stock](count-stock.md) by hand.

This does not give any money back. When all parcels of the order are back, [cancel the order](cancel-an-order.md).

## For a storefront

A guest sees the parcels of an own order:

```bash
curl -H "Visitor: $GUEST" http://127.0.0.1:4000/v1/fulfilment/my-orders/K7M-2QX-94T/parcels
```

`state` is `sent` or `returned`. The shop does not know whether a parcel has arrived.

## If it does not work

| Answer | What to do |
|---|---|
| 409 `only a confirmed order can be sent` | The order waits for its payment, or is cancelled |
| 409 `the shop does not have the money of this order, so look at its payment` | The provider has refused, or does not answer. Look at the [payment](refund-a-payment.md#give-money-back), and try again with a new key |
| 422 `lines` `nothing_left` | Everything from this location has left. Look at `to_send` |
| 422 `not_reserved` | The order has fewer pieces here |
| 422 `not_enough` | The shelf has fewer pieces than you send. Count them, and [correct the stock](count-stock.md), in the admin or with the API |

## For modules

Follow `fulfilment.parcel` in the change log. After `sent`, `returned` comes at most once.
