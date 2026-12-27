# Data Model: Stock reservation

## `inventory.level`, new column

| Column | Meaning |
|---|---|
| `reserved` | the sum of its rows in `reservation`. It can be above `quantity` after a count |

## `inventory.reservation`

| Column | Meaning |
|---|---|
| `order_id`, `variant_id`, `location_id` | the key |
| `quantity` | above zero. What is not shipped yet |

## `inventory.market`

| Column | Meaning |
|---|---|
| `market_id` | of the catalog |
| `version` | one higher with each change |
| `locations` | their IDs, the first choice first |

No row means that the market has no locations.

## `inventory.stock_change`, new column

| Column | Meaning |
|---|---|
| `order_id` | for a parcel. Its `reason` is `shipped` |

## Change log

| Kind | ID | Action |
|---|---|---|
| `inventory.variant` | the variant | `reserved`, `released`, `stock_changed` |
| `inventory.market` | the market | `edited` |
