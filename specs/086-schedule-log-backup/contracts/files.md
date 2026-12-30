# Contract: Files

With `ECOMMINUX_SCHEDULE_LOG=/var/log/shop/schedule.log`:

| File | Meaning |
|---|---|
| `/var/log/shop/schedule.2026-12.log` | The first file of the month, in UTC |
| `/var/log/shop/schedule.2026-12.2.log` | The next one, if the month is large |
| `schedule.2026-12.1.<fingerprint>.log.gz` in the backup | The copy |

`ECOMMINUX_LOG_BACKUP` needs `ECOMMINUX_LOG_FILE` or `ECOMMINUX_SCHEDULE_LOG`. `ECOMMINUX_LOG_DAYS` and `ECOMMINUX_LOG_MB` count for all files together.
