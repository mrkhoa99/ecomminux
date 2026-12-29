# Data Model: Access as a module

| Before | After |
|---|---|
| `kernel.caller`, `kernel.role`, `kernel.role_permission`, `kernel.caller_role`, `kernel.access_key` | The same names in the schema `access` |
| Permission `kernel.manage_access` | `access.manage` |
| Commands `kernel.add_staff` and so on | `access.add_staff` and so on |
| Kinds `kernel.caller` and `kernel.role` in the change log | `access.caller` and `access.role` |

Columns, IDs and indexes stay. The view `kernel.role_permission` stays for storage changes of other modules, see [research](./research.md). `kernel.permission` and `kernel.session` stay in the framework.
