# Data Model: Scheduled jobs

## `kernel.schedule`

| Column | Meaning |
|---|---|
| `kind` | The kind of the job. A kind has one schedule at most |
| `next_at` | When the next job is added |

The first worker makes the rows. The row of a module that is gone stays, and nobody looks at it.
