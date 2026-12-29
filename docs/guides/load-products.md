# Load products from a file

This guide shows how to send many products from another program, and how to send them again when something has changed. It
is for developers of clients.

For a large file, or one that the shop should fetch every night, see [Import in the background](import-in-the-background.md).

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
curl -X POST http://127.0.0.1:4000/v1/admin/catalog/sources/erp/products \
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
curl -H "Authorization: Bearer $KEY" "http://127.0.0.1:4000/v1/admin/catalog/products?source=erp&key=A-1001"
```

All fields are in the [contract](../../specs/019-bulk-changes/contracts/http.md).

## Categories, markets and translations

A line can also say where the product belongs. The categories, markets, channels and languages must exist in the shop:

```bash
cat > places.jsonl <<'END'
{"key": "A-1002", "categories": [["Kitchen", "Cups"]], "markets": {"eu": "yes"}, "special": [{"language": "fr", "name": "Tasse"}]}
END
curl -X POST http://127.0.0.1:4000/v1/admin/catalog/sources/erp/products \
  -H "Authorization: Bearer $KEY" -H "Content-Type: application/jsonl" --data-binary @places.jsonl
```

- **A category is a path** from the top of the tree. `["Kitchen", "Cups"]` is "Cups" inside "Kitchen".
- **Products are only added to categories.** To take one out, send `"not_in_categories": [["Kitchen", "Cups"]]`.
- **A setting of a market or channel** is `yes`, `no` or `default`.
- **`special` has the values that are different** in a language, a market or a channel. Send an empty text to take one back.
- **After you rename or move a category,** change the paths in the file. Until then, these lines are refused.

All of these fields are in [their contract](../../specs/022-load-places/contracts/http.md).

## Images

A line can have addresses of photos on the web. The platform fetches them in the background, after the load:

```bash
cat > images.jsonl <<'END'
{"key": "A-1001", "images": [{"address": "https://img.example.com/front.jpg", "text": "Front"}, {"address": "https://img.example.com/small.jpg", "linked_to": {"Size": ["S"]}}]}
END
curl -X POST http://127.0.0.1:4000/v1/admin/catalog/sources/erp/products \
  -H "Authorization: Bearer $KEY" -H "Content-Type: application/jsonl" --data-binary @images.jsonl
```

A few minutes later, ask which ones are not there, and why:

```bash
curl -H "Authorization: Bearer $KEY" "http://127.0.0.1:4000/v1/admin/catalog/sources/erp/missing-images"
```

- **`images` is the complete list of your program.** A photo that is no longer in it is removed, when all others are there.
  Photos that staff have added stay at their places.
- **An address is fetched once.** When a photo changes, give it a new address, such as `front.jpg?v=2`.
- **If a server does not answer,** the platform tries again for about 1.5 hours. After that, and after other failures, the
  next load tries again.
- **Only addresses on the public internet work.** If the photos are on a machine in your own network, the operator starts
  the worker with its name: `ECOMMINUX_FETCH_FROM=erp.internal`. Everybody who can load products can then fetch images from
  this machine.

All fields are in [their contract](../../specs/023-load-images/contracts/http.md).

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
