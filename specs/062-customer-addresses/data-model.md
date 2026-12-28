# Data Model: Customer addresses

## `customer.address`

| Column | Meaning |
|---|---|
| `id`, `version` | |
| `account_id` | The customer. The addresses go when the account goes |
| `usual` | At most one for each account |
| `name`, `street`, `city` | 1 to 200 characters |
| `company`, `region` | Up to 200 characters, or empty |
| `postcode` | Up to 12 letters and digits, with spaces and hyphens, or empty |
| `country` | Two letters, such as `FR` |
| `phone` | Up to 50 characters, or empty |

## Change log

The kind `customer.address`, with `created`, `edited` and `deleted`. If another address becomes the usual one, both are `edited`.
