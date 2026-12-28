# Contract for modules: Guest cart after sign-in

- `customer::api::when_guest_signs_in(function)`: a hook for `Module::hooks()`. The function gets the transaction and a `GuestSignedIn`.
- `GuestSignedIn`: `customer` is the ID. `guest` and `owner` are the callers before and after as text, as `Caller` writes them.
- If the function fails, the sign-in fails. Never refuse because of what the guest has.
- `Caller::is_visitor()`: somebody who has not signed in.
