# Read the audit record

Each command of staff, apps, agents and the system leaves an **entry**: who ran it, for whom, when, what it changed,
and the result. Shoppers leave none.

This guide is for shop owners who look something up, with the help of an operator, and for developers who show the
record in a page.

## On the command line

```bash
docker compose up --wait postgres
export DATABASE_URL=postgres://postgres:postgres@127.0.0.1:54320/postgres
cargo run -p hello -- audit
```

It prints one line for each entry, the newest first:

```text
8123  2026-12-22T14:05:09Z  agent 12 (Text helper) for staff 3 (Anna)  catalog.rename_product  saved  catalog.product:12 renamed
```

| Question | Command |
|---|---|
| Who changed this product? | `audit --record catalog.product:12` |
| What did Anna and her agents do since Friday? | `audit --staff 3 --since 2026-12-18` |
| What did this agent do? | `audit --caller "agent 12"` |
| What was refused? | `audit --result not_allowed` |

You can use several options together. Times are in UTC. For the next page, add `--before` with the ID of the last
entry.

## In code

The caller needs the permission `kernel.read_audit`:

```rust
let search = AuditSearch { staff: Some(3), ..AuditSearch::default() };
let entries = database.audit(&caller, &search).await?;
```

An entry has the first 100 changed records, and the number of all of them. `database.audit_changes` gives the
others.

## What the results mean

| Result | Meaning |
|---|---|
| `saved` | The command and its changes were saved |
| `repeated` | The same request came again, and got the first answer. Nothing changed |
| `not_allowed` | A permission was missing. The entry names it |
| `unknown_caller` | The caller was switched off, or its key was cancelled |
| `unknown_result` | The connection was lost while saving, and this attempt saved nothing |
| Others, such as `conflict` | The command failed, and nothing was saved |

## What is only in the program's log

- Everything that shoppers do, signed in or not. It would be most of the record, and nobody asks for it: what they
  ordered is in the order.
- Access keys that are unknown, expired or cancelled.
- Commands whose caller left before there was a result (`caller_left`).
- Failed commands whose entry could not be saved, for example because the database was not available.

## Rules

- You do not write anything for the record. Choose clear words in `tx.record`, because shop owners read them.
- The input and the output of a command are not in the record. If a module needs old values, it keeps its own history.
- Nobody can change an entry or remove a chosen one. `database.remove_old_audit(KEEP_AUDIT)` removes those older
  than 1 year. Until the platform has scheduled jobs (F14), your project must call it.
- Somebody with direct access to the database can still change the record.
