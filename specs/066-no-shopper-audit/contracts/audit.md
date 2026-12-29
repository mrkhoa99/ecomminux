# Contract: No audit entries of shoppers

It changes the contract of [spec 007](../../007-audit-record/contracts/audit.md):

| Caller | Entry |
|---|---|
| `staff`, `app`, `agent`, `system` | For each command, whatever the result |
| `visitor`, `customer` | None |

- The caller decides, and not the command. A module cannot change it.
- To follow what shoppers change, use the change log.
