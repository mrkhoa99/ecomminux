# Contract for modules: Capture and refund

## Refund with a change

```rust
let refund = payment::api::refund(tx, &NewRefund { payment, amount, reference: None, note: None }).await?;
```

It is saved with the command. A job asks the provider afterwards. The change log has `payment.refund` and `payment.capture`, with `created`, and later once `done` or `refused`.

## A provider

- `holds_first`: `Approved` only means that the money is held.
- `can_refund`: without it, refunds are refused.
- `move_money` does it. The same `key` must never move money twice.
- `find_move` says what became of it, or `None` only if the provider has never heard of this key.
- `MoveAnswer::Refused` only if it is certain that no money has moved and none will.
