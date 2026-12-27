# Data Model: Tax calculation

## `tax.country`

| Column | Meaning |
|---|---|
| `id`, `version` | |
| `country` | such as `FR`, once |
| `classes`, `percents`, `starts` | arrays of the same length, one place for each rate. Percentages are in millionths. A start is in microseconds since 1970, and null means always |

## `tax.market`

| Column | Meaning |
|---|---|
| `market_id`, `version` | of the catalog |
| `prices_include_tax` | |
| `shipping_class` | null: in proportion to the goods |

## `tax.product`

| Column | Meaning |
|---|---|
| `product_id` | of the catalog |
| `class` | never `standard`. A product that is not here is standard |

## Change log

| Kind | ID | Action |
|---|---|---|
| `tax.country` | the ID of the row | `created`, `edited` |
| `tax.market` | the market | `created`, `edited` |
| `tax.product` | the product | `changed` |

## The calculation

1. Each line gets the rate of its class: the one with the latest start that is not after the moment. Without one, the standard rate.
2. Shipping gets the rate of its class, or is split over the rates of the goods by their value.
3. All parts with the same rate are added. The tax of this sum is calculated and rounded once.
4. It is split over its parts by their value.
