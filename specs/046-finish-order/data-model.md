# Data Model: Finish an order

## `"order".purchase`

| Column | Change |
|---|---|
| `state` | `pending`, `confirmed` or `cancelled` |
| `cancel_reason` | new. `payment_declined`. Null unless it is cancelled |
| `finished_at` | new. Null while it is pending |

An index finds the pending orders of payments.

```text
pending -> confirmed
        \-> cancelled
```

## Change log

| Kind | ID | Action |
|---|---|---|
| `order.order` | the order | `confirmed`, `cancelled` |

## Follower and job

`order.payments` follows `payment.payment`. It adds `order.finish` with the ID of the order.
