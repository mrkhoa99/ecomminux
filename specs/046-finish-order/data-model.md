# Data Model: Finish an order

## `sales.purchase`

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
| `sales.order` | the order | `confirmed`, `cancelled` |

## Follower and job

`sales.payments` follows `payment.payment`. It adds `sales.finish` with the ID of the order.
