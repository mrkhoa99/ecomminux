# Quickstart: Delete and export the data of a customer

1. Register, save an address, and place an order.
2. `GET /v1/customer/me/data` shows all of it.
3. `DELETE /v1/customer/me` with the password. The session does not work any more.
4. As staff, the order is still complete, and `GET /v1/admin/sales/orders-of-deleted-customers` has it.
