# Contract for modules: Fulfil an order

- `sales::api::lock_order(tx, id)`: the state and the payment. Nobody else can change the order until the end of the command.
- `sales::api::own_order(database, caller, number)`: an order of this caller.
- `sales::api::confirmed_orders(database, after, limit)`: IDs, for building an index.
- `sales::api::BEFORE_CANCEL`: a check before staff or buyers cancel an order. It does not run if a payment is declined.
- `payment::api::take(database, payment)`: takes held money and waits for the result. Never call it inside a transaction.
- `payment::api::has_money(tx, payment)`: may the goods leave? True if the money was taken or received, or is paid at the door.
