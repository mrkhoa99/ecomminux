# Data model: Second step at staff sign-in

Schema `second_step`. It has only IDs of staff, and no foreign key to `access`, because each module owns its data.

## `phone`

One row for each person who has ever begun a setup. Every change locks it, so two requests with the same code cannot both be right.

| Column | Meaning |
|---|---|
| `staff_id` | Primary key |
| `secret` | Encrypted. Empty if no phone counts |
| `last_step` | The 30 seconds of the last code that was used. Only later ones count |
| `new_secret`, `new_until` | A phone that waits for its first code, for 10 minutes |

## `spare_code`

| Column | Meaning |
|---|---|
| `staff_id`, `fingerprint` | Primary key. A used code is deleted |
| `is_new` | Belongs to the phone that waits |
