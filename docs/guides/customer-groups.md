# Customer groups

Each customer is in one group. A new shop has these:

| ID | Code | Name |
|---|---|---|
| 1 | `general` | General. Every new customer is in it |
| 2 | `wholesale` | Wholesale |
| 3 | `retailer` | Retailer |
| 4 | `vip` | VIP |

You can rename all of them, and delete all but `general`. A group can have [its own prices](set-prices.md#prices-for-a-customer-group).

You need a key with `customer.view` to look, and `customer.edit` to change something.

**Add a group:**

```bash
curl -X POST http://127.0.0.1:4000/v1/admin/customer/groups -H "Authorization: Bearer $KEY" \
  -H "Idempotency-Key: group-1" -H "Content-Type: application/json" \
  -d '{"code": "resellers", "name": "Resellers"}'
```

**Find a customer** by the whole address, or everybody in a group with `?group=2`:

```bash
curl "http://127.0.0.1:4000/v1/admin/customer/accounts?email=anna@example.com" -H "Authorization: Bearer $KEY"
```

One customer by the ID is at `/v1/admin/customer/accounts/12`. In the [admin](run-the-admin.md), "Customers" finds them too, and the page of a customer has "Change the group".

**Put up to 1,000 customers in a group.** They leave the one before:

```bash
curl -X PUT http://127.0.0.1:4000/v1/admin/customer/group-members -H "Authorization: Bearer $KEY" \
  -H "Idempotency-Key: move-1" -H "Content-Type: application/json" \
  -d '{"group": "2", "customers": ["12", "15"]}'
```

## Good to know

- Before you delete a group, move its customers to another one.
- The code never changes. The name is for staff, and customers do not see it.
- `customer.view` shows the names, email addresses and saved addresses of all customers. Give it only to people who need it.

## In a module

```rust
let group = customer::api::group_of(tx.db(), customer).await?;
```
