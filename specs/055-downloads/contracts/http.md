# HTTP Contract: Downloadable products

## Staff

- `POST /v1/admin/download/files/product_file`, with `download.edit`: sends a file, see [Store files](../../../docs/guides/store-files.md).
- `PUT /v1/admin/download/variants/{variant}`, with `download.edit`. The answer is `{"version": "1"}`:

```json
{"version": null, "files": ["12", "13"], "downloads": 5, "days": 30}
```

- `GET /v1/admin/download/variants/{variant}`, with `download.view`: `version`, `files`, `downloads` and `days`.
- `GET /v1/admin/download/orders/{order}/files`, with `download.view`: `files` as for the buyer, and `started` with `file` and `at`.
- `POST /v1/admin/download/orders/{order}/renewal`, with `download.renew`: the limits begin again.

| Problem | Status |
|---|---|
| A file was not sent by this caller | 422 `files[0]` `not_found` |
| Another variant has the file | 422 `files[0]` `taken` |
| The variant is not downloaded, or somebody else was faster | 409 |

## Buyer

`GET /v1/download/my-orders/{number}/files`. The list is empty until the order is confirmed:

```json
{"files": [{"file": "12", "variant": "7", "sku": "BOOK", "product_name": "Book", "name": "book.pdf", "type": "application/pdf",
  "size": "48213", "left": 4, "ends_at": "2027-01-27T09:00:00Z", "open_until": null}]}
```

`POST /v1/download/my-orders/{number}/files/{file}/download`:

```json
{"address": "/files/3f0c...", "name": "book.pdf", "size": "48213", "open_until": "2026-12-29T09:00:00Z"}
```

`GET` the address with the same `Visitor`. It supports `Range`. While a download is open, starting it again gives the same answer and does not count.

| Problem | Status |
|---|---|
| Not an own order, or not a file of it | 404 |
| Not confirmed, not paid, or a limit is reached | 409 |
