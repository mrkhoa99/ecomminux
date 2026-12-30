# Quickstart: The log of the scheduled jobs is backed up

1. `mkdir -p /tmp/shop/backup`, and write a line to `/tmp/shop/schedule.2020-01.log`.
2. Start a shop with `ECOMMINUX_SCHEDULE_LOG=/tmp/shop/schedule.log ECOMMINUX_LOG_BACKUP=/tmp/shop/backup`.
3. A moment later, the old file is only in `/tmp/shop/backup`, compressed. `/tmp/shop` has a file for this month.
