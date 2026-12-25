# Data Model: Hooks

No tables.

| Type | Purpose |
|---|---|
| `CheckPlace<I>` | A named place for checks. `I` is what they get |
| `AdjustPlace<I, V>` | A named place for adjustments. `V` is the value, and `I` is what they need to know about it |
| `Place` | Either of them, for the list of the owner |
| `Hook` | The code that a module adds at a place |
| `Checking<I>` | What a check gets: the input, the caller, read-only access to the data, and a way to refuse |

## Rules, checked at the start

- The name of a place is `<module>.<name>`, with the same letters as a permission. The description is not empty.
- A module does not list the same name twice.
- The place of each hook is in the project, with the same kind and types.
- `replaced_by` names a place of the same module that exists.

A mistake ends the start with code 2, before any storage changes.

## A check place in a command

```text
place.run(tx, input)
  |- for each hook, in the order of the modules
  |    |- reads data? first time: savepoint, read-only
  |    |- refuses ----------> remember the problems, continue
  |    |- fails ------------> stop. Nothing can be saved
  |- was read-only: back to the savepoint
  |- any problems? ---------> invalid_input, with all of them
```
