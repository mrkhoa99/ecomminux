# Data model: Background worker

## Job

Table `kernel.job`. A finished job is deleted.

| Field | Rules |
|---|---|
| `id` | Unique. Stays the same in every attempt |
| `kind` | `<module>.<job>` |
| `input` | JSON, up to 64 KB |
| `state` | `waiting`, `running` or `given_up` |
| `attempts` | How often it was taken. Together with `id`, the proof that a worker still has it |
| `next_at` | When any worker may take it. While it runs, this is when the worker loses it |
| `added_at` | When its command was saved |
| `error` | Why the last attempt failed. No input and no personal data |

```text
            taken                 finished
  waiting --------> running --------------> (deleted)
     ^                 |  |
     |  failed, or     |  |  last attempt, or the reason will not pass
     |  given back     |  v
     +-----------------+  given_up ---> waiting (by an operator), or deleted
```

A running job whose `next_at` has passed is taken like a waiting one.

## Follower

It has no table of its own. Its place in the change log is in `kernel.reader`, see F4.
