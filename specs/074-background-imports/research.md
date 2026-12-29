# Research: Imports in the background

## Which code runs the lines

**Decision**: the load that exists. Its work already takes lines from a channel and sends results to another one. Today HTTP is on both ends. For an import, a job is.

**Rationale**: the same checks and the same messages, without a second copy.

**What must change**: splitting bytes into lines moves from the crate for HTTP to the kernel. The registry gets a list of all loads by the name of their command, so the module `import` needs no other module.

## Continue after a crash

**Decision**: after each group of up to 100 lines, one transaction saves the number of the last line, the totals and the refused lines. A new attempt reads the file from the start. It only remembers the keys of the lines that are done, and does not run them.

**Rationale**: keys that repeat are noticed in the whole file, and nothing about keys must be saved. Reading 1 GB takes seconds, and loading it takes many minutes.

**The gap, and how it is closed**: a worker can be killed after some lines of a group ran and before the position is saved. The group then runs again. That is safe for the products, but `added` would become `unchanged` in the totals. So a line that changes something saves its result in the same transaction, in the table `import.fresh`. A repeated group runs all of its lines again. They are `unchanged` now, but the row in `import.fresh` says what they did the first time, and that counts. The rows are deleted when the position is saved. Lines that are unchanged or refused change nothing, so they can simply run again.

This is the way in which `finish_with` already ends a job together with a command.

**Refused**: saving all lines in a table first. A file of 1 GB would be written to the database twice.

## One long job or many short ones

**Decision**: a job works for about one minute, saves its position, and adds the next one.

**Rationale**: an attempt has a longest time, a new version of the program can start in between, and a cancelled import stops soon. Each part begins with reading the file again, so the time grows as needed when that takes long.

## Not too many at once

**Decision**: a job loads one group at a time, and only one import of a kind is active. The others wait in the table, not in a worker.

## As whom

**Decision**: the caller is saved, for an app or agent with the ID of its access key, and each line runs as this caller. The load already checks the permission for each group.

**Rationale**: otherwise somebody with only the permission for imports could change prices. With the ID of the key, an import stops when the key is cancelled. Leaving out apps was the first idea, but almost everybody who uses the API today is one.

## The address

**Decision**: the fetching that exists for images, with the same protection against addresses inside the network. Its limit of 2 minutes gets 2 more seconds for each megabyte that a file of the kind can have.

**Rationale**: 1 GB in 2 minutes needs 70 megabits per second, which many servers do not give.

## Every night

**Decision**: one schedule, `import.nightly`, at 3:30. It starts all saved imports that are switched on.

**Refused**: a time for each saved import. Schedules are in the code, and staff can only move them. If shops need several times a day, that is a change of the module `schedule`.

## Measurements

On 2026-12-29 on a laptop, with a release build.

| What | Result | Goal |
|---|---|---|
| 18,000 products, compared with a load over a connection, in turns | 11% more time | 20% |
| Memory during a file of 936 MB with 20,000 products | 39 MB, and 15 MB before | 200 MB more |
| A small job next to three imports, 20 times | done after 1.0 second at most | begins within 5 seconds |
