# Contract: Gatekeeper

```rust
impl Module for AccessControl {
    fn gatekeeper(&self) -> Option<Arc<dyn Gatekeeper>> { Some(Arc::new(Gate)) }
}
```

| Function of `Gatekeeper` | When |
|---|---|
| `ask(transaction, caller, permission)` | Before each command, and before each read that needs a permission. Never for visitors, customers and the system |
| `owner_of(database, key)` | A request has an access key. It gives the ID of the caller, of the key, and whether it is an agent |
| `staff_behind(database, id)` | A command has failed, and the recorder wants to know for whom it was |
| `names(database, ids)` | Somebody shows the names of callers |

- An error means "refused". There is no way to say "perhaps".
- `ask` must not change anything, and must not call another service.
