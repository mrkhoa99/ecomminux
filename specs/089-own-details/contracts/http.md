# Contract: HTTP

All need the session of the customer. Without it, the answer is 401.

| Request | Body | Answer |
|---|---|---|
| `PUT /v1/customer/me` | `{"name": "..."}` | `null` |
| `PUT /v1/customer/me/password` | `{"password": "...", "new_password": "...", "device": "..."}` | As for signing in, with a new `session` and `device` |
| `POST /v1/customer/me/email-changes` | `{"email": "...", "password": "...", "device": "...", "channel": "eu_web"}` | `null` |
| `PUT /v1/customer/me/email` | `{"code": "..."}` | `null` |

`device` can be left out. The second and the third count as 50 requests, and take no `Idempotency-Key`. The other two need one.

| Mistake (422) | Meaning |
|---|---|
| `name`: `invalid` | Empty, longer than 100 characters, or with control characters |
| `password`: `wrong`, `blocked` | As for signing in |
| `new_password`: `invalid` | Not 8 to 200 characters |
| `email`: `invalid` | Not an address |
| `email`: `same` | The account has it already |
| `email`: `too_often` | Asked 3 times in the last hour |
| `email`: `taken` | Only for the confirmation: somebody has registered it meanwhile |
| `code`: `invalid` | Unknown, used, replaced, older than an hour, or of another customer |
