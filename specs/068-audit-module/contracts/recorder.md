# Contract: Recorder

## In a module

```rust
impl Module for Audit {
    fn recorder(&self) -> Option<Arc<dyn Recorder>> { Some(Arc::new(Entries)) }
    fn operator_commands(&self) -> Vec<OperatorCommand> { vec![/* `audit` */] }
}
```

| Function of `Recorder` | When | If it fails |
|---|---|---|
| `saved(transaction, ended)` | Before the commit, also for a repeated command. It can give back the ID of its entry | Nothing is saved |
| `failed(database, ended, lost)` | After a failure. `lost` is the ID from `saved`, if nobody knows whether the commit has worked | The log has the attempt |

`Ended` has the command, the caller, the staff member it was for, the result, the missing permission and the changed records. It never has the input or the output.

- The recorder hears of all callers, also of shoppers. Which of them it records is its decision.
- `saved` must not call another service, because a transaction is open.
- Saving can still fail after `saved`, for example at a constraint that is checked last. So it must write only to the transaction, which is then undone.
- A dry run is not told to `saved`, because it changes nothing. A refused one is told to `failed`.

## Commands for operators

```rust
OperatorCommand::new("audit", "Set up storage, then show who did what, newest first", show)
    .option(OperatorOption::new("staff", "The ID of a staff member").checked(is_a_number))
```

`show` gets the database and the given options, and gives the text to print. Every command also has the options for the database. A wrong name, or one that is used twice, stops the program with
a message that names the module.

## Names of callers

`database.caller_names(&ids)` gives the names of staff, apps and agents. `Caller::id_in("agent 12")` gives the ID in the text of a caller.

## Over HTTP

| Before | After |
|---|---|
| `GET /v1/kernel/audit` | `GET /v1/admin/audit/entries` |
| `GET /v1/kernel/audit/{entry}/changes` | `GET /v1/admin/audit/entries/{entry}/changes` |

## On the command line

`ecomminux audit` and its options stay the same.
