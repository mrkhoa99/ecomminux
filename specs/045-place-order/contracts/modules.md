# Contract for modules: Place an order

## Orders

- The kind `order.order` in the change log says `created` for each new order.
- The purpose of its payment is `order.order/{id}`, and the order of its reservation and its codes is the same ID.

## An endpoint that prepares something

```rust
#[derive(Serialize, Deserialize)]
struct PlaceOrder { /* what the client sends */ }

impl Prepare for PlaceOrder {
    type Command = SaveOrder;

    async fn prepare(&self, database: &Database, caller: &Caller) -> Result<SaveOrder, CommandError> {
        // Ask companies here. There is no transaction yet.
    }
}

Endpoint::prepared::<PlaceOrder>(Method::Post, "/channels/{channel}/orders")
```

- The permission is that of the command. It is checked before `prepare`.
- `prepare` does not run for a repeat. The client gets the first answer.
- `prepare` can run more than once before the command is saved, so it must not change anything.
- It has 30 seconds.
