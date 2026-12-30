# Research: Own log files of modules

## A line of `tracing`, not a second system

**Decision**: a macro writes a normal line of `tracing` with a fixed event name and the field `log`. The program chooses the file from this field.

**Rationale**: request, job, format, tests and error reports work without any new code. There is no global state that a module must get from somewhere.

**Refused**: a fixed target instead of the event name. Reports and the log would not say which module wrote the line.

**Refused**: an object that writes to a file itself. It would have no request ID, and would need the settings of the operator in every module.

## A folder of their own

**Decision**: with `/var/log/shop/shop.log`, the files are `/var/log/shop/shop.own/<name>.2026-12.log`.

**Rationale**: a module cannot collide with the log of the shop, of another shop or of the scheduled jobs. Everything in this folder with a right name belongs to us, so
the backup also finds logs that no module uses any more.

## Only once, except for problems

**Decision**: `info` lines are only in the own file. Warnings and errors are in both.

**Rationale**: own logs are for many lines that would hide the others. A problem must be where people look for problems.

## Limits

**Decision**: 1,000 names for each copy of the program, and 100 open files. The one that was not used for the longest time is closed.

**Rationale**: many systems allow only 1,024 open files for one program, and requests need them too.

## A file for each month

**Decision**: the maintainer decided on 2026-12-30 against a file for each day. The log of the shop keeps one for each day.

**Rationale**: logs of modules are often small, and many suppliers would make very many files.

**Refused**: a single file for each log. It would never be finished, so it could never be compared with its backup and removed.
