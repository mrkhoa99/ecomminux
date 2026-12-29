# Contract: HTTP

It adds to the [contract of C1](../../010-products/contracts/http.md), and follows the same rules.

| Request | Permission | Answer |
|---|---|---|
| `POST /v1/admin/catalog/categories` | `catalog.manage_categories` | `{"id": "5", "version": "1"}` |
| `PATCH /v1/admin/catalog/categories/{id}` | `catalog.manage_categories` | the same, with the new version |
| `PUT /v1/admin/catalog/categories/{id}/place` | `catalog.manage_categories` | the same. The version does not change |
| `DELETE /v1/admin/catalog/categories/{id}` | `catalog.manage_categories` | `{"id": "5"}` |
| `PATCH /v1/admin/catalog/categories/{id}/products` | `catalog.edit` | `{"id": "5"}` |
| `GET /v1/admin/catalog/categories` | `catalog.view` | the whole tree |
| `GET /v1/admin/catalog/categories/{id}` | `catalog.view` | one category |
| `GET /v1/admin/catalog/categories/{id}/products` | `catalog.view` | a page of products |
| `GET /v1/admin/catalog/products/{id}/categories` | `catalog.view` | the categories of a product |

## Add and edit a category

```json
{"name": "Men", "description": "", "visible": false, "parent": "1", "after": "7"}
```

Only `name` is needed. Without `parent`, it is at the top. An edit has `version`, and `name`, `description` or `visible`.

## Places

Adding and moving a category, and placing products, use the same fields:

- `"position": "first"` or `"position": "last"`
- `"after": "7"`: directly after this one
- Only one of the two is allowed. Without both, it is the last.

`PUT .../place` has `{"parent": "1", "position": "first"}`. Without `parent`, the category moves to the top level.

## Read the tree

```json
{
  "items": [
    {"id": "1", "version": "1", "parent": null, "level": 1, "name": "Clothing", "visible": true, "shown": true},
    {"id": "5", "version": "2", "parent": "1", "level": 2, "name": "Men", "visible": true, "shown": true}
  ]
}
```

It is a list in the order of the tree: each category comes directly before those inside it. `shown` says whether shoppers
can see it. `GET .../{id}` has the description too.

## Products of a category

```json
{"put": ["9", "4"], "after": "7", "remove": ["3"]}
```

- `put` adds products or moves them, in this order. Without `after` and `position`, new ones come last and the others stay where they are.
- A product that does not exist is a problem of its field, such as `put[1]` with the code `unknown`. Removing one that is not there changes nothing.

`GET .../products` gives the same items as the list of products. `?inside=true` adds the products of all categories inside
it. They then come in the order of their IDs. `?archived=true` adds archived products.
