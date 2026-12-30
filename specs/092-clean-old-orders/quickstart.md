# Quickstart: Clean old orders of deleted customers

1. Place an order as a customer, pay and send it, and delete the customer.
2. `UPDATE sales.deleted_customer_order SET ordered_at = ordered_at - interval '11 years'`, and set `finished_at` of the order back by two days.
3. Look at the preview and clean, as in [the guide](../../docs/guides/delete-or-export-a-customer.md#clean-old-orders).
4. The order has no name any more. Its invoice has it.
