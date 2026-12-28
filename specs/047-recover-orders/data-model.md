# Data Model: Recover stuck orders

No new tables or columns.

| Name | Kind | What it does |
|---|---|---|
| `order.open` | follower of `order.order` | Adds `order.watch` for each new order that has a payment |
| `order.watch` | job | After an hour: finishes the order, or fails and is tried again |

An order is **stuck** if it is `pending` and was placed more than an hour ago.

| Permission | Allows |
|---|---|
| `order.edit` | new. Try a stuck order again |
