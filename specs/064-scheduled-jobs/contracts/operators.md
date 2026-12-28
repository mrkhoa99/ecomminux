# Contract for operators: Scheduled jobs

`GET /status` at the operator address has the next time of each schedule. The list is empty until the first worker has started:

```json
"schedules": [{"kind": "kernel.remove_old_audit", "next_at": "2026-12-29T02:30:00Z"}]
```

`jobs` in the same answer now also has the four kinds of the platform:

| Kind | Time in UTC | Removes |
|---|---|---|
| `kernel.remove_old_requests` | 2:10 | Retry keys and their answers after 1 day |
| `kernel.remove_old_changes` | 2:20 | Changes after 7 days |
| `kernel.remove_old_audit` | 2:30 | Audit entries after 1 year |
| `kernel.remove_unused_files` | 2:40 | Files that nothing has used for a day |
