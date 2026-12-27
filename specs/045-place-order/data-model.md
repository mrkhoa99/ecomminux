# Data Model: Place an order

The schema is called `order`, which is a word of SQL, so it always has quotes.

## `"order".purchase`

| Column | Meaning |
|---|---|
| `id` | |
| `number` | for people, nine symbols without hyphens. Once |
| `owner` | who has ordered, as in the cart |
| `channel_id`, `market_id` | |
| `state` | `pending`. O2 adds more |
| `currency` | |
| `goods`, `discount`, `shipping`, `tax`, `total` | in the smallest unit. `shipping` is null if nothing is shipped |
| `prices_include_tax` | |
| `shipping_method`, `shipping_name` | null if nothing is shipped |
| `email`, `name`, `company`, `street`, `city`, `region`, `postcode`, `country`, `phone` | |
| `discounts`, `taxes` | JSON, a copy for reading |
| `payment_id` | null if it costs nothing |
| `created_at` | |

`total = goods - discount + shipping`, and `+ tax` if prices do not include it.

## `"order".line`

| Column | Meaning |
|---|---|
| `purchase_id`, `place` | the place in the cart, from 0 |
| `product_id`, `variant_id`, `sku` | |
| `name`, `options` | in the main language. `options` is JSON |
| `quantity` | |
| `total`, `discount`, `tax` | |

## Change log

| Kind | ID | Action |
|---|---|---|
| `order.order` | the order | `created` |
