# HTTP Contract: Request limits

Every address can answer this:

```text
HTTP/1.1 429 Too Many Requests
Retry-After: 2
```

```json
{"status": 429, "title": "Too Many Requests", "code": "too_many_requests", "request_id": "...",
  "detail": "you send too many requests. Send this one again after the seconds in the header \"Retry-After\""}
```

Nothing was done. Send the same request with the same `Idempotency-Key` again.

## Settings

| Setting | Meaning | Without it |
|---|---|---|
| `--requests-per-minute`, `ECOMMINUX_REQUESTS_PER_MINUTE` | For one sender. 0 is without a limit | 3000 |
| `--requests-at-once`, `ECOMMINUX_REQUESTS_AT_ONCE` | For one sender. 0 is without a limit | 8 |
| `--proxies`, `ECOMMINUX_PROXIES` | IP addresses and networks, with commas | `127.0.0.1,::1` |

## Status

`GET /status` at the operator address has `"limits": {"senders": 12, "refused": 0}`, or `null` with the role `worker`.
