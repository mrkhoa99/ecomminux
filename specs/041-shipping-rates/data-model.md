# Data Model: Shipping rates

## `shipping.method`

| Column | Meaning |
|---|---|
| `id`, `version` | |
| `market_id`, `currency` | of the catalog. They never change |
| `code` | 1 to 40 lowercase letters, digits or underscores, once in each market. It never changes, because orders will name it |
| `name` | 1 to 100 characters, for buyers |
| `active` | |
| `countries` | empty for all of the market |
| `only_postcodes`, `not_postcodes` | how a postcode begins, in large letters without spaces and hyphens. Empty for no rule |
| `free_from` | in the smallest unit of the currency |
| `limits`, `prices` | arrays of the same length. A limit is in grams, and only the last one can be null, for any weight |

## `shipping.weight`

| Column | Meaning |
|---|---|
| `variant_id` | of the catalog |
| `grams` | 1 to 1,000,000,000 |

## Change log

| Kind | ID | Action |
|---|---|---|
| `shipping.method` | the method | `created`, `edited` |
| `shipping.weight` | the variant | `changed` |

## Why a method is not offered

| Reason | Meaning |
|---|---|
| `country` | it is not for this country |
| `postcode_missing` | it has a rule for postcodes, and the address has none |
| `postcode` | it is not for this postcode |
| `weight_missing` | its price depends on the weight, and a variant has none |
| `too_heavy` | |

The first one in this order counts.
