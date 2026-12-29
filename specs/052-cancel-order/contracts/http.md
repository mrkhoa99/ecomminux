# HTTP Contract: Cancel an order

## Staff

`POST /v1/admin/sales/orders/{order}/cancel`, with `sales.cancel`:

```json
{"reason": "not_available"}
```

`reason` is `cancelled_by_buyer`, `not_available`, `not_accepted` or `other`. Buyers see it.

```json
{"id": "12", "number": "K7M-2QX-94T", "state": "cancelled", "money": "goes_back"}
```

| `money` | Meaning |
|---|---|
| `nothing` | There is nothing to give back |
| `goes_back` | The shop gives it back by itself |
| `by_hand` | Staff must give it back |
| `not_known` | The provider has not answered yet. If there is money, it goes back |

An order that is cancelled already: 409.

## Buyers

`POST /v1/sales/my-orders/{number}/cancel` with `{}`. The same answer. An order that is not pending: 409.

## Money that is not back yet

`GET /v1/admin/payment/owed-payments`, with `payment.view`. A list, the oldest first. Each item is the payment, with its `money` as in Y3.

## Let held money go again

`POST /v1/admin/payment/payments/{payment}/release` with `{}` and `payment.refund`, after a release was refused. Only for a cancelled payment with held money, otherwise 409.

## Changes

- A payment has `cancelled_at`.
- `reference` in a refund is also allowed if the payment is cancelled and its provider cannot refund. Such a refund is `done` at once.
- The capture or the receipt of a cancelled payment: 409.
