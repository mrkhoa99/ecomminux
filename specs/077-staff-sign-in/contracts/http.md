# HTTP contract: Staff sign-in, and managing staff and roles

All below `/v1/admin/access`.

## Without a sign-in

| Request | Body | Answer |
|---|---|---|
| `POST /sessions` | `email`, `password` | `session`, `expires_at` |
| `POST /sessions/steps` | `continue`, `step`, `answer` | The next step, or `session`, `expires_at` |
| `POST /password-resets` | `email` | Always the same |
| `PUT /password` | `code`, `password` | `session`, `expires_at`. For an invitation and for a reset |

If a module has added a step, `POST /sessions` and `PUT /password` answer `{"step": "phone_code", "continue": "...", "expires_at": "..."}` instead of a session.

A wrong address or password is 422 `password` `wrong`. After 10 wrong passwords or answers it is 422 `password` `blocked` for 15 minutes. This is the same as for
customers. A wrong answer to a step is 422 `answer` `wrong`, and a step that has ended is 422 `continue` `invalid`. A code that does not work is 422 `code` `invalid`.

## With a sign-in

| Request | What it does |
|---|---|
| `GET /me` | ID, name, address, roles and all own permissions, so that a website can hide the rest |
| `DELETE /sessions` | Signs out on this device |

## With `access.manage`

| Request | What it does |
|---|---|
| `GET /permissions` | Name and description of each permission, sorted by name |
| `GET /roles`, `POST /roles` | `name`, `permissions` |
| `PUT /roles/{role}`, `DELETE /roles/{role}` | `PUT` with `version`. A change counts for everybody who has the role |
| `GET /staff` | Name, address, roles, `active`, and whether they have a password |
| `POST /staff` | `name`, `email`, `roles`. Sends the invitation |
| `PATCH /staff/{staff}` | `name`, `email` |
| `POST /staff/{staff}/invitation` | Sends it again. 409 for somebody who has a password |
| `PUT /staff/{caller}/roles/{role}`, `DELETE ...` | Gives or takes a role |
| `POST /staff/{caller}/switch-off`, `/switch-on` | Switching off ends all sign-ins and stops the agents of this person |

Errors: 403 with the name of the missing permission, 409 for the last active owner, 422 `email` `taken`.
