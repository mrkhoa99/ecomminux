# HTTP contract: Bulk changes

The general rules are in the [HTTP API rules](../../008-http-api-rules/spec.md).

## Load products

`POST /v1/admin/catalog/sources/{source}/products` needs the permission `catalog.edit`. `{source}` is the program that the
products come from, such as `erp`.

- The header `Content-Type` is `application/jsonl`.
- The body has one product on each line, as JSON. Empty lines are allowed.
- `Idempotency-Key` is not allowed, because a load is safe to repeat without it.

```json
{"key": "A-1001", "name": "T-shirt", "state": "active", "attributes": {"material": "cotton"}, "options": [{"name": "Size", "values": ["S", "M"]}], "variants": [{"sku": "TS-S", "values": {"Size": "S"}}, {"sku": "TS-M", "values": {"Size": "M"}}]}
{"key": "A-1002", "description": "", "variants": [{"sku": "MUG", "archived": true}]}
```

| Field | Meaning |
|---|---|
| `key` | Required. The name of the product in the source |
| `type` | The ID of a product type |
| `state` | `draft` or `active` |
| The others | As in `POST /v1/admin/catalog/products` |

What a missing field means is in the [data model](../data-model.md#what-a-line-changes).

### The answer

The status is 200 as soon as the load begins. The body has one JSON object on each line, in the order of the file:

```json
{"line": 1, "key": "A-1001", "result": "added", "id": "7"}
{"line": 2, "key": "A-1002", "result": "refused", "code": "invalid_input", "detail": "...", "problems": [{"field": "variants[0].sku", "code": "taken", "message": "Product 5 has this SKU"}]}
{"end": {"added": 1, "changed": 0, "unchanged": 0, "refused": 1}}
```

- `result` is `added`, `changed`, `unchanged` or `refused`.
- **Always look for `end`.** Without it, the load was interrupted. Send the file again.
- If the server had to stop, the last line is `{"stopped": {"code": "...", "detail": "..."}}` instead.

| `code` of a refused line | Meaning |
|---|---|
| `unreadable_line` | It is not a JSON object |
| `line_too_large` | It has more than 1 MB |
| `repeated_key` | The key was in an earlier line, and `detail` names it |
| `invalid_input` | See `problems` |
| `conflict` | The product is archived |
| `not_allowed`, `unknown_caller` | The caller has lost the permission or its key during the load |
| `internal` | A mistake in the program. The log of the server has more |

Before the load begins, the answer can be an error as everywhere else: 401, 403, 415, 422 for a wrong source, or 503 if
8 loads are already running.

## Find a product by its key

- `GET /v1/admin/catalog/products?source=erp&key=A-1001` gives a list with one product or none.
- `GET /v1/admin/catalog/products/{id}` also has `"keys": {"erp": "A-1001"}`.
