# HTTP Contract: Guest cart after sign-in

No new endpoints. These now move the carts and choices of the guest in the header `Visitor`:

- `POST /v1/customer/accounts`
- `POST /v1/customer/sessions`
- `PUT /v1/customer/password`

Their answers stay the same. Without the header, or with the session of a customer, nothing moves.
