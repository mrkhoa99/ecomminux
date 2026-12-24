# Data Model: Module Setup

## In the database

For each module that has storage changes:

| Object | Purpose |
|---|---|
| Schema `<module>` | Holds all of the module's tables |
| Table `<module>._migrations` | History of applied changes. sqlx creates and owns it |

There is no central table of modules. The list in the code is the only source of truth. A schema with no
module in the list is left alone.

## In memory

**Module**: `name`, `needs` (names of other modules), `migrations` (may be empty).

**Registry**: the checked list, sorted so that a module comes after everything it needs. When two modules
could go in either order, the order of the list decides, so every start is the same.

| Check, before any storage changes | Error |
|---|---|
| The name follows the rules | `InvalidName` |
| No name is used twice | `DuplicateName` |
| Every needed module is listed | `MissingModule` (names both modules) |
| There is no cycle | `Cycle` (names every module in it) |
| No change opts out of transactions | `ChangeWithoutTransaction` |

| Problem while applying changes | Error |
|---|---|
| An applied change has been edited | `ChangeEdited` |
| The database has a change that the program does not know | `ChangeUnknown` |
| A change fails | `ChangeFailed` (with the database's message) |

These three name the module and the change number.

## States

```text
Module:    waiting -> setting_up -> ready
Platform:  starting -> ready <-> not_ready (database lost)
           starting -> process ends with an error
```

A failed module has no lasting state, because the process ends.
