# Data Model: Customer accounts

## `kernel.session`

> The sessions moved to the module `customer` with [spec 071](../071-customer-sessions/spec.md).

| Column | Rules |
|---|---|
| `id` | |
| `customer_id` | Of the module that signs customers in |
| `fingerprint` | SHA-256 of the text. Unique |
| `expires_at` | |

Ending a session deletes it. A new one also deletes a few that have expired.

## `customer.account`

| Column | Rules |
|---|---|
| `id` | |
| `email` | In small letters. Unique |
| `name` | |
| `password` | An Argon2id hash with its settings |
| `created_at` | |
| `failures`, `failed_at` | Wrong passwords in a row, and the time of the last one. After 15 minutes without a wrong one, counting begins again |

## `customer.reset`

| Column | Rules |
|---|---|
| `id` | |
| `account_id`, `channel_id` | |
| `asked_at` | At most 3 in an hour for each account |
| `fingerprint` | SHA-256 of the code. Null until the job has made it |
| `expires_at` | An hour after the code was made |

## Change log

| Kind | Action |
|---|---|
| `customer.account` | `created`, `password_reset` |

## Job

`customer.send_reset` with the ID of the reset.
