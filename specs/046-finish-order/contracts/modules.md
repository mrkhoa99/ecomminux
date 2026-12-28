# Contract for modules: Finish an order

Follow `order.order` in the change log:

| Action | Meaning |
|---|---|
| `created` | A new order. It may not be paid |
| `confirmed` | Paid, or free. Now it can be sent. It comes once |
| `cancelled` | Not paid. Its goods and codes are free. It comes once |
