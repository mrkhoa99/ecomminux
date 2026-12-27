# Data Model: Coupon codes

## `promotion.promotion`

New column `needs_code`. It never changes. Promotions from before M2 do not need one.

## `promotion.coupon`

| Column | Meaning |
|---|---|
| `id`, `version` | the version changes with an edit, not with a use |
| `promotion_id`, `market_id` | they never change |
| `code` | in large letters. Unique in the market. It never changes |
| `uses` | in how many orders it can be used. Empty for no limit |
| `used` | in how many it is used. Always the number of its rows in `coupon_use` |
| `stopped` | staff have stopped it |

## `promotion.coupon_use`

| Column | Meaning |
|---|---|
| `coupon_id`, `order_id` | the key |
| `used_at` | |

## Change log

| Kind | ID | Action |
|---|---|---|
| `promotion.coupon` | the coupon | `created`, `edited`, `used`, `given_back` |

## Why a code does not count

| Reason | Meaning |
|---|---|
| `unknown` | there is no such code in this market |
| `stopped` | |
| `used_up` | as many orders as allowed have used it |
| `not_running` | its promotion is a draft, has not started or is over |
| `same_promotion` | a code before it in the cart has the same promotion |
| others | those of [promotions](../035-promotion-rules/data-model.md#why-a-promotion-does-not-count) |
