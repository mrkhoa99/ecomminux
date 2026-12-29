# Contract: HTTP

All of it follows the rules of [F9](../../008-http-api-rules/contracts/http.md): retry keys, errors, pages, and IDs as text.

| Request | Permission | Answer |
|---|---|---|
| `POST /v1/admin/catalog/products` | `catalog.edit` | `{"id": "12", "version": "1"}` |
| `PATCH /v1/admin/catalog/products/{id}` | `catalog.edit` | the same, with the new version |
| `PUT /v1/admin/catalog/products/{id}/state` | `catalog.edit` | the same |
| `GET /v1/admin/catalog/products/{id}` | `catalog.view` | the whole product |
| `GET /v1/admin/catalog/products` | `catalog.view` | a page: `id`, `name`, `state`, `version` |
| `GET /v1/admin/catalog/delivery-kinds` | `catalog.view` | a page: `name`, `description`, `shipped` |

## Create

```json
{
  "name": "T-shirt",
  "description": "Soft cotton",
  "options": [
    {"name": "Size", "values": ["S", "M"]},
    {"name": "Colour", "values": ["Blue", "Red"]}
  ],
  "variants": [
    {"sku": "TS-S-BLUE", "values": {"Size": "S", "Colour": "Blue"}},
    {"sku": "TS-M-RED", "values": {"Size": "M", "Colour": "Red"}, "barcode": "4006381333931"}
  ]
}
```

A product without options: `{"name": "Cookbook", "variants": [{"sku": "BOOK-1"}]}`. For something that is not shipped, a
variant has `"delivery": "virtual"`.

## Read

```json
{
  "id": "12", "version": "1", "state": "draft", "name": "T-shirt", "description": "Soft cotton",
  "options": [{"id": "31", "name": "Size", "values": [{"id": "77", "value": "S"}, {"id": "78", "value": "M"}]}],
  "variants": [
    {"id": "501", "sku": "TS-S", "barcode": null, "delivery": "shipped", "archived": false,
     "for_sale": false, "values": {"Size": "S"}}
  ]
}
```

## Edit

Send `version` and only what changes.

```json
{
  "version": "1",
  "options": [
    {"id": "31", "name": "Size", "values": [{"id": "77", "value": "S"}, {"id": "78", "value": "M"}, {"value": "L"}]}
  ],
  "variants": [
    {"id": "501", "barcode": "4006381333931"},
    {"sku": "TS-L", "values": {"Size": "L"}}
  ]
}
```

- `options` is the complete new list, in the new order. What has an ID is kept or renamed. What is left out is removed.
- `variants` has only the variants that change. With an ID, a variant is edited. Without one, it is added.
- `values` has only the values that change, with the names after this edit.
- An option can be removed only if each variant gives up its value in the same edit, with `"values": {"Size": null}`.
- An empty `description` or `barcode` removes it. `"archived": true` archives one variant.

## State

`{"version": "2", "state": "active"}`. The states are `draft`, `active` and `archived`.

## List

`?state=active` gives one state. Without it, archived products are left out. `?sku=ts-l` finds one product, also an
archived one. Pages are in the order of the IDs.

## Problems

| Code of the error | When |
|---|---|
| `invalid_input` | Wrong fields, such as `variants[2].sku` with the code `taken`, `required`, `too_long`, `too_many`, `invalid`, `repeated`, `unknown` or `in_use` |
| `conflict` | The product has changed since it was read, or this step is not possible in its state |
| `not_found` | There is no such product |
