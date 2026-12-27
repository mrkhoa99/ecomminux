# Data Model: Stock levels

## `inventory.location`

| Column | Meaning |
|---|---|
| `id`, `version` | |
| `code` | 1 to 40 small letters, digits and `_`. Unique. It never changes |
| `name` | 1 to 100 characters |

## `inventory.level`

| Column | Meaning |
|---|---|
| `variant_id`, `location_id` | the key |
| `quantity` | 0 to 1,000,000,000 |
| `version` | one higher with each change |

No row means that nobody has entered a level.

## `inventory.stock_change`

| Column | Meaning |
|---|---|
| `id` | newer ones are higher for the same level |
| `variant_id`, `location_id` | |
| `change` | above or below zero. Zero only for a first count of zero |
| `quantity` | the level after it |
| `reason` | `counted`, `received`, `returned`, `damaged`, `lost`, `other`, `loaded` |
| `note` | up to 200 characters |
| `changed_at` | |

Rows are only added.

## Change log

| Kind | ID | Action |
|---|---|---|
| `inventory.variant` | the variant | `stock_changed` |
| `inventory.location` | the location | `created`, `edited` |
