# Data Model: Base prices

## `pricing.base_price`

| Column | Type | Rule |
|---|---|---|
| `variant_id` | bigint | of the catalog, without a foreign key, because the table belongs to another module |
| `market_id` | bigint | the same |
| `micros` | bigint | millionths of the currency, 0 to 10^18 |
| `currency` | text | that of the market |
| `version` | bigint | from the sequence `price_version` |

The key is (`variant_id`, `market_id`). No row means no price.

## Change log

| Kind | ID | Action |
|---|---|---|
| `pricing.variant` | the variant | `base_price_changed`, also for a new or removed price |

There is one entry for each variant and command, also if a line of a file changes several markets.
