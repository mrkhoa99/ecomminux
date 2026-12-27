# Data Model: Prices in the index

Version 3 of the index `search.products`. Both tables have the column `slot` and a partition for each.

## Table `search.price`

What a product costs. For each market in which a channel offers it, there is exactly one row for every moment from the writing on.

| Column | Rule |
|---|---|
| `product_id`, `market_id` | IDs of the catalog |
| `starts_at`, `ends_at` | from the start on, until before the end. `-infinity` and `infinity` for the first and the last one |
| `micros` | the lowest price of its variants for sale, for one piece, in millionths. Null if there is none |
| `highest` | the price of its dearest variant. A filter leaves out most products with it |

## Table `search.variant_price`

The same for each variant for sale: `product_id`, `variant_id`, `market_id`, `starts_at`, `ends_at`, `micros`. A variant that has no price now or later has no row.

The currency is that of the market, which never changes.

## Change log

| Kind | Action | When |
|---|---|---|
| `pricing.price_list` | `period_changed` | Its start or end is another one. `edited` is there too |

## Tags

| Tag | On which pages | Cleared when |
|---|---|---|
| `search.prices:M:K` | those sorted or filtered by price, and the numbers of the filters | a price of a product or variant in the market M and category K changes. Without `:K` for pages without a category |
| `search.product:P` | those that show product P | also when its price changes |
