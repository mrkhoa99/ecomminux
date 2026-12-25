# Research: Audit Record

Checked on 2026-12-25 with PostgreSQL 18 in Docker on a development computer, `psql` and `pgbench`. The database had
1 million entries with 980,000 changed records. The numbers in sections 1 to 6 are from before the code was
written. Section 9 has those of the finished code.

## 1. When to write the entry of a saved command

- **Decision**: in the command's transaction, in the same statement that writes the change log. It needs no extra trip to the database, except for commands that change nothing.
- **Tested**, average time of a small change with one record, four runs each, one after the other:

| | Run 1 | Run 2 | Run 3 | Run 4 |
|---|---|---|---|---|
| Change log only | 0.66 ms | 0.61 ms | 0.55 ms | 0.61 ms |
| **With the entry (chosen)** | **0.72 ms** | **0.62 ms** | **0.82 ms** | **0.63 ms** |

- The entry costs 0.01 to 0.27 ms, about 0.1 ms on average. The limit is 1 ms.
- **Not chosen**: a reader of the change log that writes the entries later. The change log does not know the caller, and it has nothing about failed commands.

## 2. When to write the entry of a failed command

- **Decision**: after the last attempt, in a small transaction of its own, before the caller gets the error. It may take 1 second. If it fails, the attempt goes to the program's log with the caller, the command and the result.
- It runs as its own task. A caller that closes the connection after a refusal cannot stop it.
- If the caller leaves while the command is still running, there is no result to record. Nothing is saved, and the log line `caller_left` now names the caller. If the change was being saved at that moment, its entry is saved with it.

## 3. A lost connection while saving

The platform does not know if the change was saved, so it must not guess.

- **Decision**: the entry that reports `unknown_result` uses the **same ID** as the entry of the lost attempt, with `ON CONFLICT DO NOTHING`. PostgreSQL waits if that attempt is still open.
- **Tested**, with the first attempt still open:

| What happened to the first attempt | The record says |
|---|---|
| It was saved | `saved` |
| It was not saved | `unknown_result` |

## 4. Changed records

- **Decision**: a second table with one row for each record, and an index on the kind and ID.
- **Tested**: one command with 100,000 records takes 1.1 seconds more. A page that contains this entry takes 1 ms, because it reads only the first 100 records of each entry. The others have their own pages.
- **Not chosen**: a list inside the entry. One very large command would make every page that shows it slow.

## 5. Searching

- **Decision**: one index for each filter, all sorted by time. The program builds the SQL from the filters that are used.
- **Tested**, first page of 50:

| Search | Time |
|---|---|
| Newest | 1.3 ms |
| Caller, staff member, command, result or time | 0.1 to 0.4 ms |
| Changed record | 0.7 ms |
| Four filters together | 0.9 ms |
| A record without entries | 0.2 ms |
| A page in the middle | 0.2 ms |

- A page starts after the last entry of the page before. New entries therefore never move the pages.
- **Cost**: the two tables need about 0.5 KB for each entry, with the indexes.

## 6. Clean-up

- **Decision**: the same way as the change log: a command that removes 10,000 entries at a time.
- **Tested**: removing 10,000 took 0.15 seconds. Commands that ran at the same time did not become slower, and none failed.
- **Not chosen**: one table for each month. It removes faster, but somebody must create the tables in time.

## 7. Who the entry names

- The caller is saved as text, such as `agent 12`, the same text that retry keys use. The staff member behind it is saved as an ID.
- Names are read from the table of callers when somebody searches. Callers are never deleted.
- An unknown or cancelled **key** has no caller, so it is only in the log. A caller that was already known, and is switched off before its command runs, has an entry with `unknown_caller`.

## 8. Dates on the command line

- **Decision**: the crate `humantime`, only in `cli`. It reads and prints dates such as `2026-12-20T14:05:00Z` and has no dependencies.
- **Not chosen**: `chrono` or `jiff`. They know time zones and calendars, which nothing here needs yet. The kernel uses the standard `SystemTime`, so this choice can change later.

## 9. The finished code

Measured on the same computer, with a debug build.

**SC-004**, middle time of 3,000 commands that change one record, one run after the other:

| | Run 1 | Run 2 | Run 3 | Run 4 | Run 5 | Run 6 | Average |
|---|---|---|---|---|---|---|---|
| Before F7 | 1.44 ms | 1.40 ms | 1.50 ms | 1.47 ms | 1.46 ms | 1.45 ms | 1.45 ms |
| With F7 | 1.55 ms | 1.51 ms | 1.43 ms | 1.34 ms | 1.52 ms | 1.34 ms | 1.45 ms |

The difference is smaller than the noise, and far below the limit of 1 ms.

**SC-003**, 1 million entries, the slowest of 10 for each search: 1 to 4 ms. The first search of all took 120 ms,
because it also opened the connection. The limit is 1 second.

**Tests**: 21 breaks that were made in the code on purpose were all caught.
