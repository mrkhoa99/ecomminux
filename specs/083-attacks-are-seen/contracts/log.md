# Contract: Log

| Level | Text | Fields |
|---|---|---|
| `WARN` | a staff member is blocked for 15 minutes after 10 wrong passwords or codes | `staff`, the ID |
| `WARN` | one sender enters wrong passwords for many accounts | none |

Both are inside the span `request`, with its `id`, and are sent as [reports](../../../docs/guides/read-the-log.md#send-errors-to-another-service).
