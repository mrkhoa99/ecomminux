# Data model: Strangers cannot block an account

`access.device` and `customer.device`:

| Column | Meaning |
|---|---|
| `caller_id` or `account_id` | Whose device it is |
| `fingerprint` | SHA-256 of the text |
| `failures`, `failed_at` | As in `access.login` and `customer.account`, but only for this device |
| `used_at` | The last sign-in. The oldest goes when there are more than 5, and each after a year |

`access.open_step.device_id` is the known device that has begun the sign-in. Its wrong answers count there.
