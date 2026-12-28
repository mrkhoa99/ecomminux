# Data Model: Downloadable products

| Table of `download` | What it has |
|---|---|
| `variant` | `variant_id` of the catalog, and the `version` of its files and limits |
| `file` | `file_id` of the kernel, its variant and its place. A file belongs to one variant only |
| `limits` | `downloads` and `days`, or null for no limit, with `set_at`. Rows are only added |
| `start` | A download that counts: `order_id`, `file_id`, the `owner`, `started_at` and `open_until` |
| `renewal` | `order_id`, and since when its limits begin again |

## Rules

- The limits of an order are the last ones before it was placed. If there were none, the first ones after it.
- Allowed are `downloads` times the pieces. Used are the starts of this order and file after the renewal.
- The days begin when the order is confirmed, or renewed.
- Whoever adds a `start` or a `renewal` holds the lock of the order.

## Change log

| Kind | Action |
|---|---|
| `download.variant` | `created`, `edited` |
| `download.start` | `started` |
| `download.renewal` | `renewed`, with the ID of the order |
