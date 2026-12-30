# Data model: Local days for daily jobs

`schedule.local_day`, one row for each job and channel:

| Column | Meaning |
|---|---|
| `job` | The kind of the job |
| `channel_id` | Of the catalog |
| `day` | The last local day that was done, or the day when the job first saw the channel |
