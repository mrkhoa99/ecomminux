# Research: Log file

## The date is in the name

**Decision**: with `/var/log/shop/shop.log`, the file of a day is `shop.2026-12-29.log`. If it is full, the next one is `shop.2026-12-29.2.log`.

**Rationale**: nothing is ever renamed. Several copies of the program then find the same name by themselves.

**Refused**: always writing to `shop.log` and renaming it at midnight. Two copies that do this at the same moment could write over the file of a whole day.

## Two limits

**Decision**: 14 days and 1,000 MB. A file is full at a tenth of the size.

**Rationale**: the number of days alone does not help against an error that comes thousands of times in a second. With tenths, a file is soon finished and backed up.

## Backup instead of deleting

**Decision**: a finished file goes to the backup at once, not when it is old. The server keeps its copy for 14 days, because reading it there is easier.

**Rationale**: the maintainer wants to keep every line. A backup on the day of deletion would not help if the disk breaks before.

**Decision**: the name in the backup has the start of the fingerprint (SHA-256) of the lines. So two servers never write over each other, and a second try gives the same name.

**Decision**: without a place for backups, nothing is deleted, and the log warns. **Refused**: deleting then, because nobody would notice that the log is gone.

**Decision**: the storage code of the shop files is used, so folders and S3 work. **Refused**: the same place as the files of the shop, because the log can have private data, and some of those files are public.

## Looking at the file

**Decision**: once in a second, or after each megabyte of its own lines, each copy looks at the name for now, whether the file is still there, and how large it is.

**Rationale**: other copies write to it too, so counting the own lines is not enough. Looking for each line would be slow.

## No library

**Decision**: about 200 lines of our own. `tracing-appender` has files for each day, but no limit for the size and no backup. `flate2` compresses. It is in the project already, through other libraries.

## If writing fails

**Decision**: the line is only in the error output. The error output says that the file has a problem, at most once a minute. The program tries again each second.

**Rationale**: a shop without a log file is better than no shop. The message does not go through the log itself, because it would come back to the broken file.
