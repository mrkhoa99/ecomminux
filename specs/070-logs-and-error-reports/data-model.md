# Data Model: Logs and error reports

No tables. A `Report` has:

| Field | Meaning |
|---|---|
| `level` | `error` or `warning` |
| `source` | The part of the program, such as `ecomminux_kernel::command::database` |
| `place` | File and line. Empty for libraries from outside |
| `message` | Our sentence. Empty for libraries from outside |
| `fields` | Numbers, yes/no and allowed texts, of the newest one |
| `request` | The ID that the client also got, of the newest one |
| `count`, `first_at`, `last_at` | Since the last time that it was sent |
