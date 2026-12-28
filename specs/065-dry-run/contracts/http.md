# HTTP Contract: Dry run

Send any change with the header `Dry-Run: true`. An `Idempotency-Key` is not needed, and is not used up.

```text
HTTP/1.1 200 OK
Dry-Run: true
```

```json
{"output": null, "changes": [{"kind": "customer.group", "record_id": "5", "action": "deleted"}]}
```

| Problem | Status |
|---|---|
| The change itself would be refused | the same as without the header |
| `dry_run_not_supported`: this endpoint cannot do it | 400 |
| `wrong_dry_run`: the header is not `true` or `false`, or is there twice | 400 |

A read changes nothing, so it answers as always. Messages of companies, such as notices of a payment provider, do not know this header.
