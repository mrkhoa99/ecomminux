# Contract: HTTP

It adds to the contracts of [C1](../../010-products/contracts/http.md) and
[C2](../../011-custom-attributes/contracts/http.md), and follows the same rules.

| Request | Permission | Answer |
|---|---|---|
| `POST /v1/admin/catalog/product-types` | `catalog.manage_attributes` | `{"id": "5", "version": "1"}` |
| `PATCH /v1/admin/catalog/product-types/{id}` | `catalog.manage_attributes` | the same, with the new version |
| `GET /v1/admin/catalog/product-types/{id}` | `catalog.view` | one type |
| `GET /v1/admin/catalog/product-types` | `catalog.view` | a page of whole types |

## Make and edit a type

```json
{
  "name": "Shoes",
  "attributes": ["material", "sole"],
  "options": [{"name": "Size", "values": ["36", "37", "38"]}],
  "delivery": "shipped"
}
```

- Only `name` is needed.
- An edit has `version` and only what changes. `attributes` and `options` are complete new lists.
- Taking out an attribute that products have a value for is the problem `attributes` with the code `in_use`.
- `{"version": "2", "archived": true}` archives the type. `false` restores it, and allows no other change in the same request.
- The list leaves out archived types, except with `?archived=true`.

## Products

- `POST /products` and `PATCH /products/{id}` have the new field `"type": "5"`. `GET` shows it, or `null`.
- A product without `options` in `POST` gets those of its type. Send `[]` for a product without options.
- A value for an attribute that the type does not have is a problem such as `attributes.alcohol`, with the code `unknown`.
- If a new type does not have an attribute that still has a value, the problem is `type` with the code `in_use`. Its message names the attributes.
- `GET /products?type=5` lists only products of this type. It can be used together with `state`, but not with `sku`.
