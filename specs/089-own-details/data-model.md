# Data model: Customers change their own details

`customer.email_change`, one row for each time that a customer asks:

| Column | Meaning |
|---|---|
| `account_id`, `channel_id` | Who has asked, and on which website |
| `email`, `old_email` | The new address, and the one for the warning |
| `asked_at` | For the limits |
| `open` | False after it was used, or replaced by a newer one or a new password |
| `fingerprint`, `expires_at` | Of the code. Null until the job has made it, and after it is closed |

Some rows older than two days go each time a customer asks.
