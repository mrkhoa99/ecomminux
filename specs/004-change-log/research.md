# Research: Change Log

Checked on 2026-12-25 with PostgreSQL 18 and a throwaway Python program. Nothing here was measured in Rust yet.

## 1. How a reader finds new entries

- **Decision**: a reader's position is a PostgreSQL **snapshot**, a value that says which transactions were finished at one moment. New entries are those visible in the new snapshot but not in the old one, sorted by entry ID.
- **Tested under load**: 20 writers ran 10,000 commands on 50 records. 7,976 were saved and 2,024 were rolled back. The reader's connection was killed 139 times. It received all 15,928 entries, each once, with none in the wrong order for its record.

| Alternative | Result in the same test |
|---|---|
| Read entries with an ID above the last one | Missed 918 entries |
| Sort by transaction ID, and read only transactions older than every open one (our reindex post) | 4,485 entries in the wrong order for their record |

- **Why the second one fails**: PostgreSQL gives a transaction its ID at its first change. A command can get its ID first, wait for a lock, and edit the record second.
- **A second problem with it, tested**: an open transaction in *another* database on the same server stopped the reader. The snapshot reader continued.
- **Not chosen**: a lock around the log makes all commands wait (FR-004). Logical replication needs a server setting and extra rights, and a stopped reader can fill the disk.

## 2. When entries are written

- **Decision**: `tx.record` only remembers the entry. All entries of a command are written with one statement, just before the check and `COMMIT`.
- **Rationale**: by then the command holds the locks of every record it edited, so entry IDs follow the order of the edits. It is also one round trip, however many entries there are.
- **Limit**: the order is certain only when commands lock the record they report. Editing the record's own row does that. A command that edits only a part, such as a price row, must lock the main record first. The guide will say so.
- **Cost, tested**: the middle time of a small command rose from 1.02 to 1.15 ms on a local database.

## 3. A command that forgets

- **Decision**: at the end, each command, including a nested one, must have called `tx.record` or `tx.nothing_to_record`, or have run a nested command that did. If not, it fails as `Internal`, with its name in the log.
- **Honest limit**: this finds a forgotten call, not a wrong one. A command can record one product and also edit another.

## 4. What an entry holds

- **Decision**: a kind (`catalog.product`), a record ID (a 64-bit number), an action (`edited`) and a time.
- Kind and action must be fixed text in the code, and the ID must be a number, so the Rust compiler refuses a name or an email address there.

## 5. One copy of each reader

- **Decision**: the copy holds a PostgreSQL advisory lock on its own connection, without an open transaction. A reader can then call a webhook without breaking the rule against network calls inside a transaction.
- **Tested**: a second copy was refused. The lock was free 0.2 ms after the first copy's connection was killed.
- **Second protection**: saving a position also checks that nobody else moved it. After a lost connection, two copies could briefly work on the same outside call. Its receiver uses the entry ID to ignore the second one.
- **Limit**: these locks need a direct connection, not a pooler such as PgBouncer in transaction mode.

## 6. Work and position together

- **Decision**: a reader that stores results in the shop's database does it with a command. The position moves in the same transaction, so a repeat has no second effect. Time limits and retries come from F3.

## 7. Speed when far behind

- **Tested**: with 1.1 million entries, a reader that was 100,000 behind read them in about 2 seconds, 500 at a time. The slowest batch took 95 ms. This is reading only, without the reader's own work.

## 8. New changes: wait or ask

- **Decision**: a reader asks again after a short pause. There is no `NOTIFY` yet, because PostgreSQL makes transactions that use it save one after another, which conflicts with FR-004. This is known PostgreSQL behavior that we did not measure. F8 may choose again.

## 9. Restoring a backup on another server

- **Problem, tested**: transaction IDs belong to one server. After a dump and restore on another server, a reader saw **0 of 1,102,000** entries, without an error.
- **Decision**: the kernel saves the server's identity. If it is different at the start of the program, the old entries are removed and every reader must rebuild. An ordinary database user can read the identity (tested).

## 10. Removing old entries

- **Decision**: delete in groups of 10,000. In the same transaction, mark each reader that had not finished one of them, counting only the kinds it reads. A marked reader gets an error until it rebuilds.
- **Alternative**: one table for each day. Removing is then cheaper, but it needs regular maintenance. Choose it when a real shop needs it.
