# Research: Module Setup

Checked on 2026-12-24 with sqlx 0.9.1, Rust 1.100.1 and PostgreSQL 18, by reading the sqlx source and
running a throwaway program.

## 1. How to apply storage changes

- **Decision**: use sqlx's `Migrator`, one per module, with the history table in the module's schema.
- **Rationale**: it already commits a change together with its history row, detects edited changes by checksum, and takes a database lock. Version 0.9 can set the history table's name and create the schema.
- **Alternatives**: one shared history (two modules would both have a change number 1). Our own runner (more code for the same result).

Tested: 100 rounds of 5 concurrent setups with two modules. No errors, and every change was applied
once. The copies ran inside one program, so the implementation also tests real processes.

## 2. The connection used for setup

- **Decision**: open a private pool with exactly one connection, only for setup, and always close it, also after an error. Never use the application's pool.
- **Rationale**: when a change fails, `Migrator::run` returns without releasing its lock. The lock belongs to the connection, so closing the connection releases it.
- **Tested**: after a failed change, 1 lock was still held through a normal pool, and 0 after closing the private pool. A held lock would block every other copy.
- **Alternatives**: a plain connection. The public `run` does not compile with one inside a spawned task, and `run_direct`, which does, is hidden in the sqlx documentation.
- **Consequence**: setup needs a direct connection. It does not work through PgBouncer in transaction mode.

## 3. Keeping each module's tables apart

- **Decision**: one PostgreSQL schema per module, with the module's name. Set `search_path` to it before that module's changes run.
- **Rationale**: `CREATE TABLE item` then goes to the right schema by default. Tested.
- **Name rules**: `^[a-z][a-z0-9_]{0,39}$`, and not `public`, `information_schema` or anything that starts with `pg_`. The name is used in SQL text, so this check is also a security check.

## 4. Changes that cannot run in a transaction

- **Decision**: refuse them (`-- no-transaction` files) with an error that names the module and the change.
- **Rationale**: FR-006 says a failed change leaves nothing behind. Without a transaction we cannot promise that.
- **Cost**: `CREATE INDEX CONCURRENTLY` is not possible, so adding an index to a very large table blocks writes. This is fine now, while tables are empty. It needs its own spec before large shops upgrade.

## 5. A database that is newer than the program

- **Decision**: stop, and name the module and the unknown change.
- **Rationale**: running old code on newer storage is not safe by default.
- **Cost**: during a rolling release, an old copy that restarts will not start again. Copies already running are not affected.

## 6. Database not available

- **Decision**: at start, try for 30 seconds (can be changed), report "not ready", then exit with an error. Once running, keep running and report "not ready" until the database returns.

## 7. Where the status is shown

- **Decision**: a separate operator address in every role, by default `127.0.0.1:4001`.
- **Rationale**: the module list is useful to an attacker, so it does not belong on the shop's public address. A worker needs a health check too.

## 8. Not included

- **A database user per module**, so that the database itself enforces principle II. Useful later, but it complicates the first setup.
- **Adding modules while running, and undoing changes.** Both are out of scope in the spec.
- **testcontainers.** `#[sqlx::test]` with `compose.yaml` does the job with one dependency less.
