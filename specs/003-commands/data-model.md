# Data Model: Commands

This spec adds no tables.

## Types

| Type | Purpose |
|---|---|
| `Command` | Trait: a name, input checks, a time limit, and the change itself |
| `Database` | Runs commands with `execute`, and gives read-only connections with `read` |
| `Tx` | The open transaction. Runs SQL with `db`, and other commands with `run` |
| `Problems` | A list of invalid fields. Each has a field, a code and a message |
| `Version` | A 64-bit number that goes up by one with each edit |

A command's name is `<module>.<action>`, such as `catalog.create_product`.

## Record versions

A table whose records are edited by people or agents has the column `version bigint NOT NULL DEFAULT 1`.

## Errors

| `CommandError` | Meaning | What the caller can do |
|---|---|---|
| `Invalid` | The input is wrong. Lists every problem | Correct it |
| `NotAllowed(permission)` | The caller does not have this permission (spec F6) | Ask for access |
| `UnknownCaller` | The access key is not valid, or the caller is switched off (spec F6) | Sign in again, or get a new key |
| `NotFound` | The record does not exist | Stop |
| `Conflict` | The record has changed, or the change is not possible now | Read again, then decide |
| `KeyReused` | The retry key belongs to another request (spec F5) | Use a new key for each action |
| `AlreadyDone` | The request was done, but its answer can no longer be read (spec F5) | Look at the data |
| `Temporary` | A time limit, a lost connection, or a conflict after 3 attempts. Nothing was saved | Try again later |
| `UnknownResult` | The connection was lost while saving | Check, or send again when spec F5 exists |
| `Internal` | A mistake in our code. The caller sees no details | Report it |

## States of one attempt

```text
check input -> open transaction, set limit -> run -> check before saving -> COMMIT -> saved
     |                                         |              |                |
  Invalid                         error: nothing saved   nothing saved     connection lost: UnknownResult
```
