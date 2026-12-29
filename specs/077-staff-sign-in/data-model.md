# Data model: Staff sign-in

## `access.login`

One row for each staff member with an address.

| Column | Meaning |
|---|---|
| `caller_id` | The staff member. Primary key |
| `email` | In small letters, unique |
| `password` | The Argon2id hash. Empty until the invitation is used |
| `failures`, `failed_at` | Wrong passwords and wrong answers to a step since the last sign-in |

## `access.session`

| Column | Meaning |
|---|---|
| `id` | In the audit record and in the log |
| `caller_id` | The staff member |
| `fingerprint` | SHA-256 of the text |
| `expires_at` | 12 hours after the start |

Signing out deletes the row. Each new sign-in deletes up to 10 expired ones.

## `access.open_step`

The password was right, but a step of another module is still open. It is a table of its own, so that a mistake in a query can never make it a sign-in.

| Column | Meaning |
|---|---|
| `caller_id`, `fingerprint` | As for a sign-in, with another text |
| `step` | The name of the open step |
| `done` | The steps before it |
| `expires_at` | 5 minutes after the start |

## `access.code`

| Column | Meaning |
|---|---|
| `id` | In the job, which makes the code and sends it |
| `caller_id` | The staff member |
| `kind` | `invitation` or `reset` |
| `asked_at` | For the limit of 3 in an hour |
| `fingerprint`, `expires_at` | Empty until the job has made the code |

A new password and switching off delete all codes, open steps and sign-ins of this person. A new address deletes the codes.
