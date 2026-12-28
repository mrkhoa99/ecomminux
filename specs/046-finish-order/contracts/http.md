# HTTP Contract: Finish an order

The general rules are in the [HTTP API rules](../../008-http-api-rules/spec.md).

## Ask for the payment

`POST /v1/sales/my-orders/K7M-2QX-94T/payment`, for the buyer of the order. The body is `{}`. It takes as long as the provider needs, up to 20 seconds.

```json
{"id": "12", "number": "K7M-2QX-94T", "state": "confirmed", "reason": null, "url": null}
```

| `state` | Meaning |
|---|---|
| `confirmed` | Paid, or it costs nothing |
| `cancelled` | Not paid. `reason` is one of the words in [payments](../../044-payment-providers/data-model.md), such as `not_enough_money` |
| `pending` | No result yet. If there is a `url`, the buyer must confirm the payment there |

- Ask again with a new retry key. A repeat with the same key gets the first answer.
- It never pays twice.
- 404 if the order belongs to somebody else.

## Read an order

There are two fields more: `cancel_reason`, which is `payment_declined` or null, and `finished_at`.
