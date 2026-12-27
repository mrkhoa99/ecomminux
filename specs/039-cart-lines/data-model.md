# Data Model: Cart lines

## `cart.cart`

| Column | Meaning |
|---|---|
| `id` | |
| `owner` | the caller as text, such as `visitor 3f…` or `app 12` |
| `channel_id` | of the catalog. Unique together with `owner` |
| `changed_at` | after 90 days, it can be deleted |

Whoever changes lines holds the lock of the cart.

## `cart.line`

| Column | Meaning |
|---|---|
| `id` | gives the order |
| `cart_id`, `variant_id` | unique together |
| `quantity` | 1 to 100,000 |

## Change log

| Kind | ID | Action |
|---|---|---|
| `cart.cart` | the cart | `changed`, `deleted` |
