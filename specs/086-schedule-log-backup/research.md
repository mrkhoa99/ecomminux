# Research: The log of the scheduled jobs is backed up

## One file for each month

**Decision**: `schedule.2026-12.log`, as for logs of modules.

**Rationale**: only a finished file can be compared with its copy. The maintainer chose months for the logs of modules, because these logs are often small.

**Refused**:

- *Copying the one file again and again*: each copy is larger, and the file still grows for ever.
- *A file for each day*: most have only a few lines.

## Files go only after their backup

**Decision**: the maintainer decided on 2026-12-30 that no log may be lost. The original goes when its copy was checked, and copies stay for ever.

**Refused**: a setting for how long copies are kept. The first plan had it. An operator who must delete old copies can do it with a rule of the storage.

## The one file of an older version

**Decision**: it stays as it is.

**Refused**: giving it the name of a month. It can be very large, another program can use it, and an older copy of the program can still write to it.

## Checks

3 deliberate mistakes were all noticed: the log is left out of the backup, it has a file for each day, and the backup only works with a log of the shop.
