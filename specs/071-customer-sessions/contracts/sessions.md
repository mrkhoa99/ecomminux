# Contract: Sessions

```rust
impl Module for Customers {
    fn sessions(&self) -> Option<Arc<dyn Sessions>> { Some(Arc::new(Desk)) }
}
```

| Function of `Sessions` | When |
|---|---|
| `owner_of(database, text)` | A request has a text that begins with `SESSION_START`. It gives the IDs of the customer and the session, or nothing |
| `is_open(transaction, owner)` | Before each command of a customer, and before each read that needs a permission |

- An error means "refused".
- `is_open` must not change anything, and must not call another service.
- `Caller::session_id()` gives the ID of the session, so that a command can end it.
- `Tx::start_session`, `Tx::end_session`, `Tx::end_sessions` and `Session` do not exist any more.
