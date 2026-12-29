# Research: Logs and error reports

## Allowed texts instead of forbidden ones

**Decision**: numbers and yes/no are sent. A text is sent only if its name is on a list, such as `command`, `cause` and `job`. Our message is a fixed sentence, so it is sent too.

**Rationale**: whoever forgets the list sends too little, and not too much. A search for "things that look like an email address" would miss names and addresses of streets.

`cause` is on the list because a report without it does not help. `CommandError` already hides values that PostgreSQL repeats. `error` is not on the list, because errors of libraries can have anything in them.

## Which lines are ours

**Decision**: those of the framework, and of the crates that have a module. Rust knows the crate of a module from its type. If that ever goes wrong, texts are left out.

## A thread with its own runtime

**Decision**: the reporter runs on one thread that does nothing else. Lines from this thread are not reported.

**Rationale**: a library for HTTP starts tasks of its own, so marking only our task would not stop a circle. It also cannot slow down requests.

- **Refused: a background job.** Errors are most important when the database is away, and jobs are in the database.

## Counting

**Decision**: the same place in the code with the same texts is one report. The first is sent at once, and later ones once a minute with their count. 200 different ones fit in memory.
