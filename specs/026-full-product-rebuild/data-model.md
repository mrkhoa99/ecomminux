# Data Model: Full product rebuild

## Table `kernel.index_record`

Records that a change concerns, and that are not written yet. Usually, it is empty.

| Column | Rule |
|---|---|
| `name` | the index, such as `search.products` |
| `record_id` | the record. It is there once, no matter how many changes concern it |

A record is added before the change counts as done, and removed in the transaction that writes it into all copies.
