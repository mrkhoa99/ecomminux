# Data Model: Safe Retries

## `kernel.request`

| Column | Type | Notes |
|---|---|---|
| `caller` | `text` | Primary key, with `key` |
| `key` | `text` | 1 to 255 characters |
| `fingerprint` | `bytea` | SHA-256 of the command's name and input |
| `answer` | `json` | Empty only while the first copy is running, so nobody else can see it empty |
| `saved_at` | `timestamptz`, indexed | For removing old keys |

It is a new storage change, `framework/kernel/migrations/kernel/0002_request.sql`.

## Types

| Type | Purpose |
|---|---|
| `RetryKey` | A key, already checked. The caller is given to `execute_once` (spec F6) |
| `Answer<T>` | The output, and `repeated`: true if the work was done by an earlier copy |

## New errors

| `CommandError` | Kind | Meaning | What the caller can do |
|---|---|---|---|
| `KeyReused` | `key_reused` | The key belongs to another request | Correct the mistake. Use a new key for each action |
| `AlreadyDone` | `already_done` | The request was done, but its answer can no longer be read | Look at the data. Do not send it again with a new key |

## What a copy finds

```text
save the key
  |- new key ------------------------> do the work, save the answer, COMMIT -> answer
  |- another copy is open: wait
  |     |- it failed ----------------> do the work
  |     |- it was saved --+
  |- key exists ----------+--> other fingerprint -> KeyReused
                               same fingerprint  -> first answer, repeated = true
```
