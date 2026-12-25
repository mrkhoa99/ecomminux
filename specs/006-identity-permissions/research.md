# Research: Identity and Permissions

Checked on 2026-12-25 with PostgreSQL 18.7, a throwaway Python program and small Rust files. The database had 2,000
callers, 51 roles and 200 permissions. These numbers are from before the code was written. In the finished kernel, the
check adds about 0.1 ms: 1.35 and 1.45 ms, then 1.16 and 1.27 ms, in a test with few callers.

## 1. A forgotten permission

- **Decision**: `Command` gets a constant without a default: `const ACCESS: Access`.
- **Tested**: a command without it does not compile. The message is "missing `ACCESS` in implementation" and shows the command.
- A permission is a Rust constant, so a typing mistake does not compile either. If the module does not declare it, the first run fails with an internal error that names the command. This cannot be found at the start, because the platform has no list of commands.

## 2. Where and when to check

- **Decision**: one query in the command's transaction, in the same statement that sets the time limit. So it needs no extra trip to the database.
- **Tested**, middle time of a small command in two runs:

| Way | Run 1 | Run 2 |
|---|---|---|
| No check | 1.15 ms | 1.21 ms |
| Check in its own statement | 1.34 ms | 1.50 ms |
| **Together with the time limit (chosen)** | **1.27 ms** | **1.17 ms** |

- The runs differ by about 0.1 ms, so the chosen way costs about that or less.
- **Tested**: 20,000 answers of the query agreed with a simple model.
- **Tested**: 8 connections sent requests while access was removed in four ways: key cancelled, agent switched off, its staff member switched off, agent expired. In each case thousands were refused, and none that started afterwards was allowed.
- **Not chosen**: keeping permissions in memory. It saves about 0.1 ms, but every copy of the platform would need to be told about each change.

## 3. The last owner

- **Decision**: a command that can remove an owner first locks the row of the owner role, then counts the other active owners.
- **Tested** with 1,000 rounds. One owner switches the other off, while the other takes the first one's role:

| Way | Rounds that left no owner |
|---|---|
| Only count | **1,000** |
| **Lock, then count (chosen)** | **0**, without deadlocks |

## 4. Gaining access

- **Decision**: two rules, checked in every command that manages access.
  1. **Giving**: the caller must have every permission that the command gives. For giving a role and adding a permission to a role, these are the new ones. For creating a key, switching a caller on and renewing an agent, these are all that the target already has.
  2. **Owners**: only an owner, or the system, can change an owner.
- Taking access away needs only the permission to manage access. Then any manager can quickly cancel a leaked key.
- **Agents cannot manage access.** An agent could otherwise create an app that has no expiry date and no staff member. The spec was changed to say so.
- **Limit**: somebody who created an app's key and kept a copy also gets what the app is given later. The guide says to replace the key first.

## 5. Access keys

- **Decision**: `ecomminux_` and 32 random bytes as hexadecimal text. The start helps tools that search for leaked keys. The random bytes come from the operating system, through `getrandom`.
- Only a SHA-256 fingerprint is saved. Slow password hashing is not needed, because nobody can guess 32 random bytes. The program makes the fingerprint, so the key never reaches PostgreSQL.
- `AccessKey` cannot be turned into JSON, so `execute_once` cannot save it. **Tested**: it does not compile.
- If the answer with a new key is lost, the person cancels that key and creates another.

## 6. Names of callers

- **Decision**: a caller has a number that is never used again. Callers are switched off, never deleted, so F7 can always show who did something.
- Only a display name is saved. Email addresses and passwords come with F19.

## 7. Permissions in the database

- **Decision**: at the start, each module's permissions are saved in a table, for the admin and for checking role edits. They are not removed automatically, because an older copy of the program may still run during an update.

## 8. Errors

- `NotAllowed` now names the missing permission.
- New kind `UnknownCaller` (`unknown_caller`): the key is wrong, expired or cancelled, or the caller is switched off. F9 needs two kinds, because HTTP has two answers: 401 and 403.
