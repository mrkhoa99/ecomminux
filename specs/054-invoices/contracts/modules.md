# Contract for modules: Invoices and credit notes

- Follow `invoicing.document` in the change log. Each document is `created` once, and never changes.
- `sales::api::order_now(db, id)`: an order as it is inside the transaction of a command.
- `sales::api::line_rates(db, id)`: the tax rate of each line. `None` for an order from before orders kept their facts.
- `sales::api::orders_of_payments(db, payments)`: the IDs of their orders, in any state.
- `payment::api::refunds(db, payment)`: refunds that are done, the oldest first.
- `payment::api::payments_of_moves(db, moves)`: the payments that these moves of money belong to.
