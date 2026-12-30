# Contract for modules

`customer.messenger` has two more functions, which a replacement must have:

| Function | Message | Content |
|---|---|---|
| `confirm_email` | `ConfirmMessage` | `email` (the new one), `channel`, `code`. The address can belong to a stranger, so say nothing about the customer |
| `warn_old_email` | `WarnMessage` | `email` (the old one), `channel` |

The change log has `renamed`, `password_changed` and `email_changed` for `customer.account`.
