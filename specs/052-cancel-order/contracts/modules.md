# Contract for modules: Cancel an order

## Payments

```rust
let money = payment::api::cancel(tx, payment).await?;
```

It is saved with the command. A second time changes nothing. The caller checks who may do it.

## Orders

After `created`, `sales.order` has at most one `confirmed` and at most one `cancelled`, and `cancelled` is always the last. Modules that work with confirmed orders must
follow `cancelled` too.

## Providers

`move_money` and `find_move` also get `MoveKind::Release`, but only if `holds_first` is true. `Done` means that the provider does not hold the money any more, also if the hold has
ended by itself. `Refused` means that it still holds it, or that it has been taken.
