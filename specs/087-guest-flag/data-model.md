# Data model: Guest flag of an order

`sales.purchase` has two new columns. The database works them out from `owner`:

| Column | Meaning |
|---|---|
| `guest` | 1 for a guest, 0 for a customer |
| `customer_id` | The customer, of the module `customer`. Null for a guest |
