# Load products from a file

This guide shows how to send many products from another program, and how to send them again when something has changed. It
is for developers of clients.

You need a key with the permissions `catalog.view` and `catalog.edit`, see [Control access](control-access.md).

**1. Write the file,** with one product on each line. `key` is the name of the product in the other program:

```bash
cat > products.jsonl <<'END'
{"key": "A-1001", "name": "T-shirt", "state": "active", "options": [{"name": "Size", "values": ["S", "M"]}], "variants": [{"sku": "TS-S", "values": {"Size": "S"}}, {"sku": "TS-M", "values": {"Size": "M"}}]}
{"key": "A-1002", "name": "Mug", "variants": [{"sku": "MUG"}]}
END
```

**2. Send it.** `erp` is a name that you choose for the other program:

```bash
curl -X POST http://127.0.0.1:4000/v1/catalog/sources/erp/products \
  -H "Authorization: Bearer $KEY" -H "Content-Type: application/jsonl" --data-binary @products.jsonl
```

**3. Read the answer.** It has a result for each line, and ends with the totals:

```json
{"line":1,"key":"A-1001","result":"added","id":"1"}
{"line":2,"key":"A-1002","result":"added","id":"2"}
{"end":{"added":2,"changed":0,"unchanged":0,"refused":0}}
```

**4. Send the file again** when something has changed. Products that are the same are passed over.

**5. Find a product** by its key:

```bash
curl -H "Authorization: Bearer $KEY" "http://127.0.0.1:4000/v1/catalog/products?source=erp&key=A-1001"
```

All fields are in the [contract](../../specs/019-bulk-changes/contracts/http.md).

## Categories, markets and translations

A line can also say where the product belongs. The categories, markets, channels and languages must exist in the shop:

```bash
cat > places.jsonl <<'END'
{"key": "A-1002", "categories": [["Kitchen", "Cups"]], "markets": {"eu": "yes"}, "special": [{"language": "fr", "name": "Tasse"}]}
END
curl -X POST http://127.0.0.1:4000/v1/catalog/sources/erp/products \
  -H "Authorization: Bearer $KEY" -H "Content-Type: application/jsonl" --data-binary @places.jsonl
```

- **A category is a path** from the top of the tree. `["Kitchen", "Cups"]` is "Cups" inside "Kitchen".
- **Products are only added to categories.** To take one out, send `"not_in_categories": [["Kitchen", "Cups"]]`.
- **A setting of a market or channel** is `yes`, `no` or `default`.
- **`special` has the values that are different** in a language, a market or a channel. Send an empty text to take one back.
- **After you rename or move a category,** change the paths in the file. Until then, these lines are refused.

All of these fields are in [their contract](../../specs/022-load-places/contracts/http.md).

## Good to know

- **Always look for `end`.** Without it, the load was interrupted. Send the whole file again. This is always safe.
- **The status 200 only says that the load has begun.** Look for lines with `"result": "refused"`. They have the reason, and
  the other products are saved.
- **The file wins.** The next load puts back a name that staff have changed, if the file has a name. Leave out what the
  other program should not decide.
- **Nothing is removed because it is missing.** To stop selling a variant, send it with `"archived": true`. To take a product
  off sale, send `"state": "draft"`.
- **A product that staff have made by hand gets the key,** if one of its SKUs is in the line.
- **A SKU is how a variant is found.** If the other program renames a SKU, rename it in the shop first.
- **A line can have up to 1 MB,** and a file any size.
- **A proxy in front of the shop** can have its own limit for the size of a body and the time of a request.
- **You can read the answer after sending everything,** as many HTTP libraries do.
