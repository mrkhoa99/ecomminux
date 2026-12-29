# Import in the background

A [load](load-products.md) needs a connection until its last line is done. An **import** does not: you send a file or give its
address, and a worker does the rest. The file has the same format, and each line has the same effect.

Everything below needs the permission `import.edit`, or `import.view` for reading, and also the permission of what is loaded, such
as `catalog.edit`.

## Import a file

```bash
curl -X POST http://127.0.0.1:4000/v1/admin/import/files/file \
  -H "Authorization: Bearer $KEY" -H "File-Name: products.jsonl" --data-binary @products.jsonl

# With the ID from the answer
curl -X POST http://127.0.0.1:4000/v1/admin/import/imports \
  -H "Authorization: Bearer $KEY" -H "Idempotency-Key: $(uuidgen)" -H "Content-Type: application/json" \
  -d '{"load": "catalog.load_product", "fields": {"source": "erp"}, "file": "17"}'
```

With `"address": "https://erp.example.com/products.jsonl"` instead of `"file"`, the worker fetches the file. `GET /loads` says what can
be imported in your shop, and which fields each needs.

## Look at it

```bash
curl -H "Authorization: Bearer $KEY" http://127.0.0.1:4000/v1/admin/import/imports/1
curl -H "Authorization: Bearer $KEY" http://127.0.0.1:4000/v1/admin/import/imports/1/refused
curl -X POST http://127.0.0.1:4000/v1/admin/import/imports/1/cancel \
  -H "Authorization: Bearer $KEY" -H "Idempotency-Key: $(uuidgen)" -H "Content-Type: application/json" -d '{}'
```

- `done` means that the whole file was read. **Look at `refused` too:** those lines changed nothing. Correct them and import the file
  again. The lines that are the same are `unchanged`.
- After 10,000 refused lines, the import stops, because the file is probably wrong as a whole.
- After a cancel, the lines that are done stay.
- An import never removes a product that is missing in the file.
- Two imports of the same kind run one after the other. Different kinds run at the same time.
- If the program is stopped or crashes, a worker goes on later. The numbers are still exact.

## Every night

```bash
curl -X POST http://127.0.0.1:4000/v1/admin/import/saved \
  -H "Authorization: Bearer $KEY" -H "Idempotency-Key: $(uuidgen)" -H "Content-Type: application/json" \
  -d '{"name": "Warehouse", "load": "inventory.load_stock", "address": "https://erp.example.com/stock.jsonl", "nightly": true}'
```

- All of them start at 3:30 in the time zone of the shop. To change this, move the schedule `import.nightly`, see
  [Run at a fixed time](run-at-a-fixed-time.md#for-staff).
- `POST /saved/{id}/run` starts one now.
- **A saved import has the permissions of whoever saved it last.** If the access key of that app is cancelled, the import fails. Then save
  it again with the new key.
- The address is [encrypted](encrypt-a-secret.md), because it can have a password in it, so the project needs a key for that. Nobody can read it
  again: the list shows only the machine.
- The machine must be on the public internet. For one in your own network, start the worker with its name:
  `ECOMMINUX_FETCH_FROM=erp.internal`.

## What is kept

Imports and their refused lines are removed after 30 days, and a file a day after its import has ended.

## For developers

There is nothing to do. Each load of a module, see `Endpoint::file`, can also be imported.
