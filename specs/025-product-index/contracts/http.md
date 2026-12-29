# HTTP Contract: Product index

## `GET /v1/admin/search/products/{id}`

Needs the permission `catalog.view`. It shows what the index has, which can be a second or two behind.

```json
{
  "id": "9",
  "looks": [
    {"channel": "eu_web", "language": "en", "name": "Sofa", "attributes": {"material": "Leather"}},
    {"channel": "eu_web", "language": "fr", "name": "Canapé", "attributes": {"material": "Leather"}}
  ],
  "variants": [{"id": "31", "sku": "SOFA-RED", "options": {"Colour": "Red"}, "attributes": {}}],
  "categories": [{"id": "2", "place": null}, {"id": "5", "place": "1099511627776"}]
}
```

`language` is `null` in a shop without languages. `place` is `null` if the product is only in a category inside this one.

| Answer | Meaning |
|---|---|
| `404 not_found` | The product is not in the index: it is not active, has no variant for sale, or no channel offers it |
| `503` | The index is not ready |
