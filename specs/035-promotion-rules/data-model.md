# Data Model: Promotion rules

## `promotion.promotion`

| Column | Meaning |
|---|---|
| `id`, `version` | |
| `market_id`, `currency` | of the catalog. They never change |
| `name` | 1 to 100 characters |
| `starts_at`, `ends_at` | as in a price list. No start means a draft |
| `percent` | in millionths, more than 0 and up to 100% |
| `amount` | in the smallest unit of the currency |
| `buy`, `free` | pieces, 1 to 1,000 each |
| `products`, `categories` | arrays of IDs. Both are empty for all products |
| `minimum` | what its products must cost together, before any discount |
| `most` | the largest discount for one cart |
| `combines` | can count together with others |

Exactly one of `percent`, `amount` and `buy` with `free` is set. `most` is not allowed with `amount`.

## Change log

| Kind | ID | Action |
|---|---|---|
| `promotion.promotion` | the promotion | `created`, `edited` |

## Why a promotion does not count

| Reason | Meaning |
|---|---|
| `no_products` | the cart has none of its products |
| `below_minimum` | its products cost less than `minimum` |
| `too_few_pieces` | not enough for a free one |
| `nothing_left` | its products cost nothing any more, or the discount is less than the smallest coin |
| `another_is_better` | it would count, but cannot be combined with what counts |
