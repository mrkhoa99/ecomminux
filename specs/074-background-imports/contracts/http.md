# HTTP contract: Imports in the background

All addresses are below `/v1/admin/import`. Reading needs `import.view`, and everything else `import.edit`. Starting or saving an import also needs the permission of what is loaded, such as `catalog.edit`.

| Request | Meaning |
|---|---|
| `GET /loads` | What can be imported, and the fields that each needs |
| `POST /files/file` | Upload a file, up to 1 GB. The answer has its ID |
| `POST /imports` | Start one: `{"load": "catalog.load_product", "fields": {"source": "erp"}, "file": "17"}`, or `"address"` instead of `"file"` |
| `GET /imports`, `GET /imports/{id}` | The newest first, with state and totals |
| `GET /imports/{id}/refused` | The refused lines, in the order of the file, in pages |
| `POST /imports/{id}/cancel` | Stops it. 409 if it has ended |
| `GET /saved`, `POST /saved`, `PUT /saved/{id}`, `DELETE /saved/{id}` | Saved imports. An address is shown only as its machine, such as `erp.example.com`. Without `address`, `PUT` keeps the old one |
| `POST /saved/{id}/run` | Starts one now. 409 if it is running |
