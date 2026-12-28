# Data Model: Customer groups

## `customer.customer_group`

| Column | Meaning |
|---|---|
| `id` | 1 is `general` |
| `version` | Grows with each new name |
| `code` | Unique, and never changes. 1 to 40 lowercase letters, digits or underscores, starting with a letter |
| `name` | For staff, 1 to 100 characters |

## `customer.account`

| New column | Meaning |
|---|---|
| `group_id` | Never empty. 1 for a new customer |

An index on `group_id` and `id` is for the list of a group.

## Change log

| Kind | Actions |
|---|---|
| `customer.customer_group` | `created`, `edited`, `deleted` |
| `customer.account` | `group_changed`, one for each customer |
