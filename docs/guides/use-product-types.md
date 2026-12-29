# Use product types

A **product type** is a kind of product that you define, such as "Shoes". It says which attributes its products have, and
prepares the options and the delivery of new ones. This guide is for developers of clients.

You need a key with the permissions `catalog.manage_attributes`, `catalog.view` and `catalog.edit`, see
[Control access](control-access.md). The attributes must exist, see [Use attributes](use-attributes.md).

**1. Make a type:**

```bash
curl -X POST http://127.0.0.1:4000/v1/admin/catalog/product-types \
  -H "Authorization: Bearer $KEY" -H "Idempotency-Key: add-shoes" -H "Content-Type: application/json" \
  -d '{"name": "Shoes", "attributes": ["material", "sole"], "options": [{"name": "Size", "values": ["36", "37"]}]}'
```

**2. Create a product with it.** It gets the option "Size", so you only send the variants:

```bash
curl -X POST http://127.0.0.1:4000/v1/admin/catalog/products \
  -H "Authorization: Bearer $KEY" -H "Idempotency-Key: add-boot" -H "Content-Type: application/json" \
  -d '{"name": "Boot", "type": "1", "variants": [{"sku": "BOOT-36", "values": {"Size": "36"}}]}'
```

**3. List the products of the type:**

```bash
curl -H "Authorization: Bearer $KEY" "http://127.0.0.1:4000/v1/admin/catalog/products?type=1"
```

All requests are in the [contract](../../specs/014-product-types/contracts/http.md).

## Good to know

- **A product without a type can use every attribute.** A product with a type can use only those of the type.
- **A required attribute counts only for types that have it**, and for products without a type.
- **Options and delivery are copied once**, when a product is created. A later change of the type is only for new products.
- **An attribute cannot be taken out while products have a value for it.** The answer says how many. Remove the values first.
- **A type can be changed, but not taken away from a product.** If the new type does not have an attribute, remove its value
  in the same request.
- **Types are archived, not deleted.** Their products still work.
