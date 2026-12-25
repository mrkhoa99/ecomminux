# Research: Commands

Checked on 2026-12-24 with sqlx 0.9.1 and PostgreSQL 18, using a throwaway program.

## 1. The shape of a command

- **Decision**: a struct with the input, and a trait with `NAME`, `validate` and an async `run`. The command is borrowed, not used up, so it can run again after a conflict.
- **Tested**: nested commands from two modules, called in a loop, inside a spawned task. All changes were saved together, or none.
- **Alternatives**: plain functions. They are shorter, but then nothing forces a name, input checks, a time limit or a record.

## 2. A failed part always fails the whole

- **Decision**: when a nested command fails, the transaction can no longer be saved, even if the outer command ignores the error.
- **Rationale**: the nested command may already have changed something. Saving would keep half of it.
- **Alternative**: a savepoint for each nested command. It would allow "try this, or else that", but it costs two more database calls each time and hides failures. A command can read first and then decide.

## 3. The check before saving

- **Problem, tested**: when a command ignores a database error, PostgreSQL cancels the transaction, but still answers `COMMIT` without an error. sqlx reported success, and **nothing was saved**.
- **Decision**: run `SET CONSTRAINTS ALL IMMEDIATE` just before `COMMIT`. It fails if the transaction was cancelled (tested), and it also makes delayed constraint checks fail here, where the error is still clear.
- **Cost**: together with the time limit, about 0.07 ms for each command on a local database. Over a network it is two more round trips, one for the limit and one for this check.

## 4. Time limit

- **Problem, tested**: when the program stops waiting for a slow query, PostgreSQL continues it and keeps its locks. The next writer waited 3.7 seconds.
- **Decision**: set `transaction_timeout` inside each transaction. With a limit of 1 second, the next writer waited 0.7 seconds. The connection pool kept working afterwards.
- **Default**: 5 seconds, including retries. A command can choose another limit. The program also stops waiting one second after the limit, in case the network hangs.
- **Not covered by that timer**: the `COMMIT` itself. Giving up there would turn a saved change into a reported failure.

## 5. Two edits of the same record

- **Decision**: a `version` column that goes up by one with each edit. The caller sends the version that it read. The command locks the row, compares, and then saves.
- **Rationale**: the caller learns the difference between "not found" and "changed by someone else".
- **Alternatives**: the time of the last edit (two edits can have the same time). PostgreSQL's hidden `xmin` (it does not survive a backup and restore).

## 6. Trying again

- **Decision**: at most 3 attempts, with a short random pause, only for a deadlock, a serialization conflict, or a connection that was lost **before** saving. The whole outer command runs again.
- **Isolation**: PostgreSQL's default, `READ COMMITTED`. Stronger levels would need many more retries on popular products. The rule for command authors is to lock a row, or put the condition in the `UPDATE`, before relying on its value.
- **Tested**: of two commands in a deadlock, PostgreSQL stopped one with code `40P01`, and the other succeeded.

## 7. Calls to outside services

- **Decision**: `run` receives only the transaction, with no HTTP client or settings. The guide states the rule, the time limit makes a violation visible, and reviewers check it.
- **Honest limit**: Rust cannot stop a developer from calling a network library inside `run`.

## 8. Changes only through commands

- **Decision**: `Database::read` gives connections with `default_transaction_read_only = on`. Only `execute` can open a transaction that writes.
- **Tested**: a write through the read pool was refused by PostgreSQL with code `25006`.
- **Limit**: this prevents mistakes, not attacks. Code can switch the setting off on purpose.

## 9. Unknown results

- **Decision**: if the connection is lost while `COMMIT` is running, return `UnknownResult`, and never try again automatically. If the database answers with an error, the result is known: nothing was saved.
- Spec F5 makes it safe for the caller to send the same request again.

## 10. What is recorded

- **Decision**: name, duration, attempts and result kind. For an internal error, also the database's error code and constraint name.
- **Not recorded**: the input, and the database's message text, because both can contain personal data.
