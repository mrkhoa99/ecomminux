# HTTP Contract: Customer accounts

A customer sends `Authorization: Bearer <session>` with every request, and no header `Visitor`. If the session has ended, the answer is 401 `unknown_caller`.

| Request | Body | Answer |
|---|---|---|
| `POST /v1/customer/accounts` | `name`, `email`, `password` | A session |
| `POST /v1/customer/sessions` | `email`, `password` | A session |
| `DELETE /v1/customer/sessions` | `{}` | `null`. Ends the session of this request, and no other |
| `POST /v1/customer/password-resets` | `email`, `channel` | `null`, also if there is no account |
| `PUT /v1/customer/password` | `code`, `password` | A session |
| `GET /v1/customer/me` | | `customer`, `name`, `email` |

A session is `{"customer": "12", "session": "ecomminux_customer_...", "expires_at": "2027-03-28T10:00:00Z"}`.

`password-resets` needs an `Idempotency-Key`, and a `Visitor` or a session. The other changes take no key, because their answers have a secret or end the session.

| Problem | Status |
|---|---|
| `name` is empty or longer than 100 characters | 422 `name` `invalid` |
| `email` is not an address | 422 `email` `invalid` |
| `password` has fewer than 8 or more than 200 characters | 422 `password` `invalid` |
| The address has an account | 422 `email` `taken` |
| The address or the password is wrong | 422 `password` `wrong` |
| 10 wrong passwords in a row | 422 `password` `blocked` |
| The code was used, is too old, or is unknown | 422 `code` `invalid` |
| `GET /me` without a session | 401 `unknown_caller` |
