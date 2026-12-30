# Quickstart: Guest flag of an order

1. Order as a guest, as in [Place an order](../../docs/guides/place-an-order.md). Register, and order again.
2. `GET /v1/admin/sales/orders` with `?guest=1`, and then with `?guest=0`. Each has one of the orders.
