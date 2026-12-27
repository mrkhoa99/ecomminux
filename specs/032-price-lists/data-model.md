# Data Model: Price lists

## `pricing.price_list`

| Column | Type | Rule |
|---|---|---|
| `id` | bigint | |
| `market_id` | bigint | never changes |
| `name` | text | 1 to 100 characters |
| `starts_at` | timestamptz | null for a draft |
| `ends_at` | timestamptz | after the start. Null for no end |
| `version` | bigint | |
| `since` | timestamptz | when the list began to be as it is. An edit of a running list that goes on does not change it |

## `pricing.list_price`

| Column | Type | Rule |
|---|---|---|
| `list_id`, `variant_id`, `quantity` | | the key. The quantity is 1 to 1,000,000 |
| `micros`, `currency`, `version` | | as in `pricing.base_price` |
| `since` | timestamptz | when this price was set |

`pricing.base_price` gets the column `since` too.

## `pricing.past_price`

| Column | Type | Rule |
|---|---|---|
| `variant_id`, `market_id` | bigint | |
| `micros`, `currency` | | the price for one piece |
| `counted_from`, `counted_until` | timestamptz | from is before until. Rows are only added |

Two indexes serve the questions for a variant: `list_price (variant_id, quantity)`, which also contains the price, and `past_price (variant_id, market_id, counted_until)`.

A price of a list counts from the latest of its `since`, the `since` of the list and `starts_at`, until `ends_at`.

## Change log

| Kind | ID | Action |
|---|---|---|
| `pricing.price_list` | the list | `created`, `edited`, `prices_changed`. Since P4 also `period_changed` |
| `pricing.variant` | the variant | `list_price_changed` |

A new period changes the price of every variant of the list, but there is only the entry of the list. A follower must also look at the start and end, because nothing is written when they come.
