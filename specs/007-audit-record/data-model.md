# Data Model: Audit Record

The tables are in the schema `kernel`, in `framework/kernel/migrations/kernel/0004_audit.sql`.

| Table | Columns | Notes |
|---|---|---|
| `audit` | `id`, `ended_at`, `command`, `caller`, `staff_id`, `result`, `missing`, `changes` | One row for each entry. No code updates it |
| `audit_change` | `audit_id`, `position`, `kind`, `record_id`, `action` | One row for each changed record. Removed together with its entry |

- `caller` is text, such as `agent 12`.
- `staff_id` is the staff member themself, or the one that an agent works for. Otherwise it is empty.
- `missing` is the missing permission. Only a `not_allowed` entry has it.
- `changes` is the number of changed records.
- Neither table has a link to `caller`, because the caller can be a visitor or the system.

Indexes: `audit` by time, and by `caller`, `staff_id`, `command` and `result`, each with time. `audit_change` by `kind` and `record_id`.

## Results

| `result` | When | Written |
|---|---|---|
| `saved` | The command was saved | With the changes |
| `repeated` | A retry key gave the first answer again | In the transaction that read the answer |
| The kind of a `CommandError`, such as `not_allowed` or `conflict` | The command was refused or failed | After the last attempt |

## Where an attempt goes

```text
saved or repeated, any caller ---------------------> record
failed
  |- staff, app, agent or system ------------------> record (log, if the entry cannot be saved)
  |- visitor --------------------------------------> log only
key unknown, expired or cancelled -----------------> log only
caller left before there was a result -------------> log only
```

The log line that every command already writes stays, and now also names the caller.
