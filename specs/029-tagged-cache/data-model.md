# Data Model: Tagged cache

## Table `kernel.cache_clear`

One row for each saved command that cleared something.

| Column | Meaning |
|---|---|
| `id` | |
| `transaction` | decides who can see it, as in the change log |
| `tags` | such as `{catalog.product:12,catalog.category:3}` |

## Table `kernel.cache_removal`

One row.

| Column | Meaning |
|---|---|
| `number` | how often old clears were removed |
| `seen` | the snapshot of the last time. The next removal takes what was visible in it |
| `at` | when that was |

## In the memory of a copy

| Part | Content |
|---|---|
| Answers | the bytes, the tags, and when somebody last asked for it |
| Clears of the last minute, at most about 100,000 | the tag, and the number of the look that found it |
