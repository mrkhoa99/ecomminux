# Data Model: Settings

## `setting.value`

| Column | Rules |
|---|---|
| `id` | In the change log and the audit record |
| `name` | Such as `email.sender` |
| `place_kind`, `place_id` | Such as `catalog.channel` and 1. Both null for the whole shop. Unique together with the name |
| `value` | Text, also for a number. Null for a secret |
| `sealed` | A secret: format, mark of the key, nonce, encrypted text. Null for all others |
| `version` | From one sequence for all rows, so a value that is reset and set again never has an old version |

A default has no row. Nor does a secret of the environment.

## Change log

| Kind | Action |
|---|---|
| `setting.value` | `created`, `edited`, `reset`, `encrypted_again` |
