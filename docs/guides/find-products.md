# Find products

The module `search` keeps a **product index**: how each product looks in each channel and language, ready to read. The worker
updates it a moment after every change. This guide is for staff who wonder why a product is not in a shop, and for
developers.

Searching and filtering for shoppers come later, with the spec X3.

## See what the index has

You need a key with the permission `catalog.view`, see [Control access](control-access.md).

```bash
curl -H "Authorization: Bearer $KEY" http://127.0.0.1:4000/v1/search/products/1
```

```json
{
  "id": "1",
  "looks": [{"channel": "1", "language": null, "name": "Sofa", "attributes": {"material": "Leather"}}],
  "variants": [{"id": "1", "sku": "SOFA", "options": {}, "attributes": {}}],
  "categories": [{"id": "1", "place": null}, {"id": "2", "place": "0"}]
}
```

There is one look for each channel and language. A `place` of `null` means that the product is only in a category inside this one.

## Why is a product not there?

If the answer is `404`, check these in this order:

1. Is the product `active`? See `GET /v1/catalog/products/1`.
2. Is one of its variants `for_sale`? It is in the same answer.
3. Does a channel offer it? See `GET /v1/catalog/products/1/offers`.

If all of this is right, look at `readers` and `indexes` in `/status` on the operator address. Does `search.products` have
changes that wait for long? Is a worker running?

If a **value** is missing, its attribute is not public or is archived. If a **category** is missing, it is hidden, or one above
it is.

## Good to know

- **The index has closed channels too,** so that everything is there when you open one. `for_sale` in the offers of a product
  also says whether the channel is open.
- **If the answer is `503`,** the index is being built for the first time.
- **After you take a module with a delivery kind out of your project,** run `ecomminux indexes rebuild search.products`.

## For developers

- The index is made as in [Keep an index](keep-an-index.md). `modules/search/src/index.rs` is a full example.
- To keep your own copy of the products, use `shop_products` and `shop_changes` from `catalog::api`. The second one knows which
  products look different after a change, for example when somebody hides a category.
- The exact entries in the change log are in the [contract](../../specs/025-product-index/contracts/changes.md).
