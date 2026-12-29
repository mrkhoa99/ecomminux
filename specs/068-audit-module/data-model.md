# Data Model: Audit as a module

| Before | After |
|---|---|
| `kernel.audit` | `audit.entry` |
| `kernel.audit_change` | `audit.entry_change`, with `entry_id` instead of `audit_id` |
| Permission `kernel.read_audit` | `audit.view`. Each role that had the old one gets the new one |

Columns, IDs and indexes stay. The first storage change of the module does all of it in one transaction.
