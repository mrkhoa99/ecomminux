# Data Model: Cart totals

## `checkout.choice`

| Column | Meaning |
|---|---|
| `id` | |
| `owner`, `channel_id` | as in `cart.cart`. Only the fingerprint of a guest is saved |
| `country`, `postcode` | null if not entered |
| `method` | the code of a shipping method, or null |
| `codes` | up to 10, in large letters |
| `changed_at` | after 90 days, the row can be deleted |

## Change log

`checkout.choice` with the ID of the row, and `changed` or `deleted`. The values are not in it.

## What is missing

| Word | Meaning |
|---|---|
| `no_lines` | The cart is empty |
| `lines` | A line cannot be bought now, see its `problem` |
| `address` | No country, or one that the market does not have any more |
| `postcode` | No method fits, and one of them needs a postcode |
| `no_shipping` | Nothing is sent to this address |
| `shipping_method` | None is chosen, or the chosen one is not offered now |
| `tax` | The shop has no tax rates for this country, or no settings |
