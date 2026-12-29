# Contract: Settings of the log file

Only for `run`.

| Flag | Variable | Default |
|---|---|---|
| `--log-file` | `ECOMMINUX_LOG_FILE` | None |
| `--log-backup` | `ECOMMINUX_LOG_BACKUP` | None. A folder, or `s3://bucket/folder` |
| `--log-backup-endpoint` | `ECOMMINUX_LOG_BACKUP_ENDPOINT` | None. Only for S3 that is not Amazon's |
| `--log-days` | `ECOMMINUX_LOG_DAYS` | 14, at least 1 |
| `--log-mb` | `ECOMMINUX_LOG_MB` | 1000, at least 10 |

An empty name is the same as none. If the file cannot be written at the start, the program ends with code 2.
