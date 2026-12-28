# Contract for modules: Dry run

- `Database::dry_run(&caller, &command)` gives a `DryRun { output, changes }`, or the error of the command.
- Every endpoint made with `Endpoint::command` can do it, without any code. `Endpoint::can_dry_run()` tells which ones.
- It counts on a rule that exists already: a command calls no network service. If one did, a dry run would not take this back.
