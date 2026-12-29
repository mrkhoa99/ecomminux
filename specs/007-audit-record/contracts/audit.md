# Contract: Audit Record

The names are final when this spec is done.

## In a module

Nothing. Every command that runs through `execute`, `execute_once` or `finish_with` is recorded.

## Reading

```rust
let search = AuditSearch {
    staff: Some(3),                              // Anna, and the agents that work for her
    since: Some(a_week_ago),
    ..AuditSearch::default()
};
let entries = database.audit(&caller, &search).await?;    // newest first

let next = AuditSearch { before: entries.last().map(|entry| entry.id), ..search };
```

The caller needs the permission `kernel.read_audit`.

| Field of `AuditSearch` | Meaning |
|---|---|
| `caller` | The caller as text, such as `agent 12` |
| `staff` | The ID of a staff member, with their agents |
| `command` | The name of a command, such as `catalog.rename_product` |
| `record` | The kind and ID of a changed record, such as `("catalog.product", 12)` |
| `result` | `saved`, `repeated` or a kind of error, such as `not_allowed` |
| `since`, `until` | From this time, and before this time |
| `before` | Continue after the entry with this ID |
| `limit` | 1 to 100 entries. Normally 50 |

All filters that are set must match.

| Field of `AuditEntry` | Meaning |
|---|---|
| `id`, `ended_at`, `command`, `result` | |
| `caller`, `caller_name` | `agent 12` and "Text helper". The system and visitors have no name |
| `staff`, `staff_name` | The staff member it was done by, or for |
| `missing` | The missing permission |
| `changes` | The first 100 changed records, each with `kind`, `record_id` and `action` |
| `change_count` | The number of all changed records |

`database.audit_changes(&caller, entry_id, skip)` gives the next 100 changed records of an entry.

## On the command line

```bash
ecomminux audit --staff 3 --since 2026-12-18
ecomminux audit --record catalog.product:12
ecomminux audit --result not_allowed --limit 100
```

The options have the names of the fields above. A date without a time means the start of that day, in UTC. It prints one line for each entry:

```text
8123  2026-12-22T14:05:09Z  agent 12 (Text helper) for staff 3 (Anna)  catalog.rename_product  saved  catalog.product:12 renamed
```

## Cleaning

`database.remove_old_audit(KEEP_AUDIT)` removes entries older than 1 year and returns how many. A shop can give another time.

## Promises

1. A saved change has exactly one `saved` entry, except for shoppers ([spec 066](../../066-no-shopper-audit/spec.md)), and a `saved` entry always has a saved change.
2. An entry never changes. There is no function to change one, or to remove a chosen one.
3. The input and the output of a command are never in an entry.
4. A command is not refused because the entry of a *failed* command cannot be saved. A *successful* command is not saved without its entry.

## Rules for the author

1. `kind` and `action` in `tx.record` are now read by shop owners. Choose clear words, such as `renamed`.
2. A command that calls `nothing_to_record` still has an entry, but nobody can find it by record. Use it only when no record changed.
