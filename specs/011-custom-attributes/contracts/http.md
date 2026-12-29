# Contract: HTTP

It adds to the [contract of C1](../../010-products/contracts/http.md), and follows the same rules.

| Request | Permission | Answer |
|---|---|---|
| `POST /v1/admin/catalog/attributes` | `catalog.manage_attributes` | `{"id": "5", "version": "1"}` |
| `PATCH /v1/admin/catalog/attributes/{id}` | `catalog.manage_attributes` | the same, with the new version |
| `GET /v1/admin/catalog/attributes/{id}` | `catalog.view` | one attribute |
| `GET /v1/admin/catalog/attributes` | `catalog.view` | a page of whole attributes |

## Add an attribute

```json
{
  "code": "material", "name": "Material", "owner": "product", "kind": "choice",
  "choices": [{"code": "cotton", "name": "Cotton"}, {"code": "wool", "name": "Wool"}],
  "required": true, "public": true
}
```

```json
{"code": "weight", "name": "Weight", "owner": "variant", "kind": "number", "unit": "kg", "min": "0.001", "decimals": 3}
```

Without `required` and `public`, both are `false`.

## Edit an attribute

Send `version` and only what changes, such as `{"version": "1", "max": "50"}`.

- `choices` is the complete new list, in the new order. A choice that is left out is removed.
- `min`, `max` and `unit` can be removed with an empty text.
- `{"version": "2", "archived": true}` archives the attribute. `false` restores it, and allows no other change in the same request.

If saved values break the new rule, the problem has the code `in_use`, and its message says how many products have such a
value.

## List

`?owner=variant` gives those of variants, and `?code=weight` finds one, also an archived one. Archived ones are left out,
except with `?archived=true`. Pages are in the order of the IDs.

## Values

Products and variants have a new field `attributes`, in requests and in answers:

```json
{
  "version": "3",
  "attributes": {"material": "wool", "season": null},
  "variants": [{"id": "501", "attributes": {"weight": "0.25"}}]
}
```

- Only the values that are named change. `null` or an empty text removes a value.
- Wrong values are problems of a field, such as `attributes.material` or `variants[0].attributes.weight`, with the code
  `unknown`, `invalid`, `too_long`, `too_small`, `too_large` or `required`.
- Numbers are text. The JSON number `0.25` is refused.
- `PUT /products/{id}/state` can answer `required` too. The number in `variants[0]` is then the place in the product.
