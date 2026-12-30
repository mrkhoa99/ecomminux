# Data model: Delete and export the data of a customer

`sales.deleted_customer_order`, one row for each order of a customer whose account was deleted:

| Column | Meaning |
|---|---|
| `purchase_id` | The order, in `sales.purchase` |
| `customer_id` | The number that the customer had. It is never used again |
| `ordered_at` | A copy of the date of the order |
| `deleted_at` | When the account was deleted |

Invoices, credit notes and parcels have the number of the order, so they are found with it.
