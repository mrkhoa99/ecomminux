# Data Model: Identity and Permissions

All tables are in the schema `kernel`, in `framework/kernel/migrations/kernel/0003_access.sql`.

| Table | Columns | Notes |
|---|---|---|
| `caller` | `id`, `kind`, `name`, `active`, `works_for`, `expires_at` | `kind` is `staff`, `app` or `agent`. An agent, and only an agent, has `works_for` and `expires_at`. Never deleted |
| `role` | `id`, `name` (unique), `owner`, `version` | One row has `owner = true`. It is created with the table, and cannot be edited or removed |
| `role_permission` | `role_id`, `permission` | No link to `permission`, so a removed module does not break a role |
| `caller_role` | `caller_id`, `role_id` | Only staff can have the owner role |
| `access_key` | `id`, `caller_id`, `fingerprint` (unique), `created_at`, `expires_at`, `cancelled_at` | At most two usable keys for each caller. Staff have none |
| `permission` | `name`, `description` | What the modules declare. Updated at each start |

The system and visitors are not in the database.

## Types

| Type | Purpose |
|---|---|
| `Permission` | A name, such as `catalog.edit`, and a description |
| `Access` | What a command needs: `Needs(&PERMISSION)` or `Public` |
| `Caller` | Who a request comes from |
| `AccessKey` | A new key. Its debug text is hidden, and it cannot be saved as JSON |

## When a caller is allowed

```text
system ----------------------------------------> yes
visitor ---------------------------------------> only public commands
staff, app, agent
  |- switched off, expired or key cancelled ---> UnknownCaller, also for public commands
  |- agent: its staff member is switched off --> UnknownCaller
  |- command is public ------------------------> yes
  |- a role has the permission ----------------> yes (agent: its staff member needs it too)
  |- otherwise --------------------------------> NotAllowed("catalog.edit")
```

## Errors

| `CommandError` | Kind | Meaning | What the caller can do |
|---|---|---|---|
| `NotAllowed(name)` | `not_allowed` | The permission is missing. The name is `owner` if only an owner may do it | Ask for access |
| `UnknownCaller` | `unknown_caller` | The key is not valid, or the caller is switched off | Sign in again, or get a new key |

## Change log

`kernel.caller` and `kernel.role` entries, such as `created`, `edited` and `switched_off`. A new or cancelled key is an `edited` entry of its caller.
