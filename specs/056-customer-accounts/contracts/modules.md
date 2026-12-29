# Contract for modules: Customer accounts

> The sessions moved to the module `customer` with [spec 071](../../071-customer-sessions/spec.md).

- `Caller::customer_id()`: the ID of a customer, or `None` for everybody else. `Caller::id()` stays for staff, apps and agents.
- `Tx::start_session(customer, keep)`, `Tx::end_session()` and `Tx::end_sessions(customer)`: only for code that has checked who somebody is.
- `Endpoint::prepared_without_retry_key::<P>(method, address, reason)`: like `prepared`, for an answer with a secret.
- `customer::api::MESSENGER`: the service that sends messages to customers. The one in the module only returns an error.
- Follow `customer.account` in the change log.
