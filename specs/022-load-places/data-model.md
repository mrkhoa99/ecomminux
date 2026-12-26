# Data Model: Load more than products

| Table | Column | Rule |
|---|---|---|
| `catalog.product_key` | `places` | the stamp after the last load of a line with places. Empty for others |

## What a line changes

It adds to the table of [C7](../019-bulk-changes/data-model.md#what-a-line-changes).

| Field | Missing | Given |
|---|---|---|
| `categories` | stay | the product is added at the end of those where it is not yet |
| `not_in_categories` | stay | the product is taken out |
| `markets`, `channels` | stay | each named one is set to `yes`, `no` or `default` |
| `special` | stay | for each place, only what is given is set. An empty text or `null` takes it back |

At most 100 paths and 100 places in a line.
