# Data Model: Pay later

## `payment.market`, new columns

| Column | Rules |
|---|---|
| `instructions` | A text or null for each method |
| `days` | A number or null for each method. Only a transfer has one |

## `payment.payment`, new columns

| Column | Rules |
|---|---|
| `later` | `on_delivery`, `transfer`, or null if a company takes the money |
| `instructions` | What the buyer has seen |
| `due_at` | The end of the time. Only for a transfer |

A payment with `later` never has a token.

## States

| Way to pay | Starts as | Can become |
|---|---|---|
| COD | `to_collect` | `received` |
| Transfer | `waiting` | `received`, or `declined` with the reason `not_paid` |

`received` and `declined` never change again.

## `sales.purchase`, new column

| Column | Rules |
|---|---|
| `wait_until` | The end of the time, as a copy. Null for all other orders. It only tells which orders are stuck |
