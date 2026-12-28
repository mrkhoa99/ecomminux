# Data Model: Cancel an order

## `sales.purchase`

| Column | Change |
|---|---|
| `cancel_reason` | also `cancelled_by_buyer`, `not_available`, `not_accepted`, `other` |
| `finished_at` | when it got its state of now |

```text
pending -> confirmed -> cancelled
        \-> cancelled
```

## `payment.payment`, new columns

| Column | Rules |
|---|---|
| `cancelled_at` | Since when the shop does not want the money. Never changes again |
| `owes` | Whether money must still go back, or may still come. Only if it is cancelled |

A payment at the door can now be `declined`. The new reason is `cancelled`.

## `payment.move`

The kind `release` lets all of the held money go. At most one that is not refused for each payment, and never next to a capture that is not refused.

## What `cancel` does

| Payment | What happens | Answer |
|---|---|---|
| `new`, `to_collect`, a transfer that is `waiting` | `declined` with the reason `cancelled` | `nothing` |
| `sent`, or `waiting` for a company | The shop goes on asking | `not_known` |
| `approved`, taken | A refund of the rest | `goes_back` |
| `approved`, held | A release | `goes_back` |
| `approved`, a capture is on its way | Its result decides | `goes_back` |
| `approved`, but the provider cannot refund | Staff | `by_hand` |
| `received` | Staff | `by_hand` |
| `declined`, or everything is refunded | Nothing | `nothing` |

## Change log

| Kind | Action |
|---|---|
| `sales.order` | `cancelled`, also after `confirmed` |
| `payment.payment` | `cancelled`, once. `declined` may come before or after it |
| `payment.release` | `created`, later `done` or `refused` |
