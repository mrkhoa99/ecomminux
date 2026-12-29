# Try a change

This guide is for developers of clients and agents. Before a client changes the shop, it can ask what would happen, and show it to a person.

**1. Send the change with the header `Dry-Run: true`:**

```bash
curl -X DELETE http://127.0.0.1:4000/v1/admin/customer/groups/5 \
  -H "Authorization: Bearer $KEY" -H "Content-Type: application/json" -H "Dry-Run: true" -d '{"version": "1"}'
```

```json
{"output": null, "changes": [
  {"kind": "customer.group", "record_id": "5", "action": "deleted"}
]}
```

- `changes` has every record that would change, also those of other modules.
- `output` is what the change would answer.
- Nothing is saved. All checks have run, so an error is the one that the change itself would give.

**2. Check that the answer has the header `Dry-Run: true`.** An older version of the platform does not know it, and would do the change.

**3. Send the same request without the header** and with an `Idempotency-Key`, when the person has said yes.

## Good to know

- You need the same permission as for the change.
- The shop can change between the two requests. The second one checks everything again.
- **A new record gets another ID** when you do it for real.
- `changes` does not have the old and new values. Read the record to show them.
- `400 dry_run_not_supported`: this endpoint cannot do it, and nothing was done. These are changes that look something up or ask a company first, such as placing an order, those
  with a secret in the answer, and files.

## For developers of modules

Every endpoint made with `Endpoint::command` can do this, and you write nothing for it. It works because [a command](write-a-command.md) calls no other service. In Rust, use
`database.dry_run(&caller, &command)`.
