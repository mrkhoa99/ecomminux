# HTTP contract: Second step at staff sign-in

All below `/v1/admin/second_step`.

| Request | Who | Body | Answer |
|---|---|---|---|
| `GET /phone` | Signed in | | `active`, `spare_codes` (how many are left), `needed` |
| `POST /setups` | Signed in, or with an open step | `continue` for an open step. `code` of the old phone, if there is one | `secret`, `url` for the picture, `spare_codes`, `expires_at` |
| `PUT /phone` | Signed in | `code` of the new phone | Nothing. The phone counts now |
| `DELETE /phone` | Signed in | `code` | Nothing |
| `DELETE /staff/{staff}/phone` | `access.manage`, and may act as this person | | Nothing |

With an open step, the first code of the new phone is the answer to the step, at `POST /v1/admin/access/sessions/steps`. A spare code can be used wherever a code is
asked, except to finish a setup.

Errors: 422 `code` `wrong`, 422 `code` `required`, 409 if there is a phone already, 422 `continue` `invalid`, 409 without a key for encryption.

Wrong codes of somebody who is signed in count too: 10 in 15 minutes, together with wrong passwords.
