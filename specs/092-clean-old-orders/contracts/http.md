# HTTP contract

| Request | Permission | |
|---|---|---|
| `GET /v1/admin/sales/orders-of-deleted-customers/old?years=10` | `sales.view` | `orders`, `needed`, `note` |
| `POST /v1/admin/sales/orders-of-deleted-customers/clean` | `sales.clean` | `{"years": 10, "orders": 48}` gives `cleaned` and `left` |
| `GET /v1/admin/sales/orders-of-deleted-customers` | `sales.view` | New: `cleaned_at` and `cleaned_at_local`, null if not cleaned |

| Error | When |
|---|---|
| 422 `years` | Not 1 to 100 |
| 422 `orders` with the code `changed` | There is another number of orders now |
| 409 | Another module began to need one of the orders at this moment |

For modules: `sales::api::keep_address_of(function)` names orders that must stay. The change log gets `sales.deleted_customer_order` with the action `cleaned` and the ID of the order.
