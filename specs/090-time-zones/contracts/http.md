# Contract: HTTP

`time_zone` is a name such as `Europe/Paris`. `POST` and `PATCH` of `/v1/admin/catalog/markets` and `/v1/admin/catalog/channels` take it, and it can be left out. For a channel, an empty text means that of
the market. A name that does not exist is 422 `time_zone` `unknown`.

These answers have it too: the lists of markets and channels (`null` for a channel without its own), and `GET /v1/catalog/open-channels/{channel}` with the one that counts.

Each time in the table has a second field with `_local` at the end, such as `2026-12-31T00:30:00+01:00`, without parts of a second. It is `null` if the time is `null`.

| Record | Times | Where `time_zone` is |
|---|---|---|
| Order | `created_at`, `finished_at`, `to_pay.until` | In the order |
| Order of a deleted customer | `ordered_at`, `deleted_at` | In the record |
| Payment, and its captures and refunds | `created_at`, `changed_at`, and for a payment `until` and `cancelled_at` | In the payment |
| Invoice, credit note | `issued_at` | In the document |
| Parcel | `sent_at`, `returned_at` | In the parcel |
| Files of an order | `ends_at`, `open_until`, and `at` of a started download | Next to `files` |
