# Read the audit record

Each command of staff, apps, agents and the system leaves an **entry**: who ran it, for whom, when, what it changed,
and the result. Shoppers leave none. The module `audit` keeps the record, so your project needs it in its list of modules.

This guide is for shop owners who look something up, with the help of an operator, and for developers who show the
record in a page.

## On the command line

```bash
docker compose up --wait postgres
export DATABASE_URL=postgres://postgres:postgres@127.0.0.1:54320/postgres
cargo run -p ecomminux -- audit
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

## Over HTTP

The caller needs the permission `audit.view`. The filters have the same names as on the command line.

| Address | What it gives |
|---|---|
| `GET /v1/admin/audit/entries?staff=3` | Entries in pages, the newest first |
| `GET /v1/admin/audit/entries/8123/changes` | All changed records of one entry, in pages |

## In code

The caller needs the same permission:

```rust
use audit::api::{Search, entries};

let search = Search { staff: Some(3), ..Search::default() };
let found = entries(&database, &caller, &search).await?;
```

An entry has the first 100 changed records, and the number of all of them. `changes_of` gives the others.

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
- Nobody can change an entry or remove a chosen one. Those older than 1 year are removed
  [every night](run-at-a-fixed-time.md#what-the-platform-removes-every-night). To keep them all, switch `schedule.remove_old_audit` off.
- Somebody with direct access to the database can still change the record.

## Keep the record somewhere else

The framework only says how each command ended. Another module can listen instead of `audit`, for example to send the
record to another system:

```rust
impl Module for OwnRecord {
    fn recorder(&self) -> Option<Arc<dyn Recorder>> { Some(Arc::new(Sender)) }
}
```

- `Recorder::saved` runs in the transaction of the command. If it fails, the command is not saved.
- `Recorder::failed` runs after a failure, and has one second.
- It hears of every caller, also of shoppers, and decides itself what to keep.
- A project has one recorder at most. Two stop the start. Without one, the shop runs, and the log warns at each start.

## Update from a version before the module

1. Add `Audit` to the list of modules in `main`. Without it, no new entries are written.
2. Stop **all** copies of the old version. Their commands fail after the update, because their table has moved.
3. Start the new version. It moves the old entries, which takes a moment for any size. Roles that could read the record
   still can.

The addresses `/v1/kernel/audit` and the permission `kernel.read_audit` do not exist any more.
