# Use categories

**Categories** are groups of products, such as Clothing > Men > T-shirts. A category can have others inside it, and a
product can be in many of them. This guide is for developers of clients.

You need a key with the permissions `catalog.manage_categories` and `catalog.edit`, see
[Control access](control-access.md).

**1. Add two categories.** The second one goes inside the first, which has the ID 1 here:

```bash
curl -X POST http://127.0.0.1:4000/v1/admin/catalog/categories \
  -H "Authorization: Bearer $KEY" -H "Idempotency-Key: add-clothing" -H "Content-Type: application/json" \
  -d '{"name": "Clothing", "visible": true}'

curl -X POST http://127.0.0.1:4000/v1/admin/catalog/categories \
  -H "Authorization: Bearer $KEY" -H "Idempotency-Key: add-men" -H "Content-Type: application/json" \
  -d '{"name": "Men", "visible": true, "parent": "1"}'
```

**2. Put products in it.** They appear in this order, before all others:

```bash
curl -X PATCH http://127.0.0.1:4000/v1/admin/catalog/categories/2/products \
  -H "Authorization: Bearer $KEY" -H "Idempotency-Key: sort-men" -H "Content-Type: application/json" \
  -d '{"put": ["9", "4"], "position": "first"}'
```

**3. Read the tree**, and then the products:

```bash
curl -H "Authorization: Bearer $KEY" http://127.0.0.1:4000/v1/admin/catalog/categories
curl -H "Authorization: Bearer $KEY" "http://127.0.0.1:4000/v1/admin/catalog/categories/1/products?inside=true"
```

All requests are in the [contract](../../specs/012-categories/contracts/http.md).

## Good to know

- **Send only what moves.** To drag a product to another place, send its ID and `"after"` with the ID of the one above it.
  Never send the whole list.
- **A new category is hidden.** `visible` is its own setting. `shown` says whether shoppers can see it, which also needs
  all categories above it to be visible.
- **With `inside=true`, products come in the order of their IDs**, because a product can have another place in each
  category.
- **A deleted category does not come back.** To take it away for a while, hide it.
- **Follow `catalog.category`** in the change log if you keep a copy, see [Follow changes](follow-changes.md). The action
  `products_changed` means: read the products of this category again.
