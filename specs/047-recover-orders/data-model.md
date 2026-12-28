# Data Model: Recover stuck orders

No new tables or columns.

| Name | Kind | What it does |
|---|---|---|
| `sales.open` | follower of `sales.order` | Adds `sales.watch` for each new order that has a payment |
| `sales.watch` | job | After an hour: finishes the order, or fails and is tried again |

An order is **stuck** if it is `pending` and was placed more than an hour ago.

| Permission | Allows |
|---|---|
| `sales.edit` | new. Try a stuck order again |
