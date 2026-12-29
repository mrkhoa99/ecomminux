# Use attributes

An **attribute** is a field that staff add to all products or all variants, such as "Material" or "Weight". Nobody has to
write code for it. This guide is for developers of clients and modules.

You need a key with the permissions `catalog.manage_attributes` and `catalog.edit`, see
[Control access](control-access.md).

**1. Add an attribute.** The code and the kind never change, so choose them with care:

```bash
curl -X POST http://127.0.0.1:4000/v1/admin/catalog/attributes \
  -H "Authorization: Bearer $KEY" -H "Idempotency-Key: add-material" -H "Content-Type: application/json" \
  -d '{"code": "material", "name": "Material", "owner": "product", "kind": "choice",
       "choices": [{"code": "cotton", "name": "Cotton"}, {"code": "wool", "name": "Wool"}]}'
```

**2. Set it on a product.** Send the version that you have read, and only the values that change:

```bash
curl -X PATCH http://127.0.0.1:4000/v1/admin/catalog/products/1 \
  -H "Authorization: Bearer $KEY" -H "Idempotency-Key: set-material" -H "Content-Type: application/json" \
  -d '{"version": "1", "attributes": {"material": "wool"}}'
```

A wrong value is refused, and the answer names the field, such as `attributes.material`. `null` removes a value.

## Kinds

| Kind | Example of a value |
|---|---|
| `text` | `"Soft"` |
| `number` | `"1.25"`, as text, so that no program rounds it |
| `yes_no` | `true` |
| `date` | `"2026-12-25"` |
| `choice` | `"cotton"`, the code of a choice |
| `choices` | `["cotton", "wool"]` |

All rules and requests are in the [contract](../../specs/011-custom-attributes/contracts/http.md).

## Good to know

- **Show names, save codes.** A product has the code `wool`. The name "Wool" is in `GET /v1/admin/catalog/attributes`, and staff
  can change it at any time.
- **Hide what is not public.** `"public": false` means that shoppers may not see the attribute. If you build a page for
  shoppers, leave these out yourself: the API for staff and apps shows all of them.
- **A rule cannot become stricter than the saved values.** The answer then says how many products to change first.
- **Follow both kinds of changes** if you keep a copy: `catalog.product` and `catalog.attribute`, see
  [Follow changes](follow-changes.md).

## Check values in a module

A hook at `BEFORE_SAVE_PRODUCT` gets the values too:

```rust
async fn wool_only(mut check: Checking<'_, Product>) -> Result<(), CommandError> {
    let wool = AttributeValue::Text("wool".to_owned());
    if check.input.attributes.get("material") != Some(&wool) {
        check.refuse("attributes.material", "invalid", "Only wool is allowed");
    }
    Ok(())
}
```

If your module needs its own fields, keep them in its own tables. Staff can archive an attribute, so a module cannot rely
on one.
