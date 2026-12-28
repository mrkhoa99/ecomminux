# Contract for modules: Payment providers

## Take a payment

```rust
// In the command that creates the order:
let id = payment::api::start(tx, &NewPayment {
    purpose: format!("sales.order/{order}"),
    market,
    provider: "test".to_owned(),
    token: Token::new("approve"),
    amount,
}).await?;

// After it is saved, without a transaction:
let payment = payment::api::settle(&database, id).await?;
```

- `start` checks that the market offers the method, and saves the payment with your change. A second payment for the same purpose is a conflict, unless the first was declined.
- `start` has the errors of a trial, see the [HTTP contract](http.md), but `provider`: `not_offered` if the market does not offer the method. A purpose has 1 to 200 characters.
- `settle` asks the provider, for up to 20 seconds. Call it as often as you like. It never pays twice.
- `payment.state` can still be `sent` or `waiting` afterwards. Then tell the buyer that the payment is being checked, or send them to `url`.
- If nobody calls `settle`, a job does it after one minute.
- **Follow the change log for the result.** `payment.payment` with `approved` or `declined` comes exactly once, whoever has found it.

## Add a provider

```rust
fn hooks(&self) -> Vec<Hook> {
    vec![payment::api::add_provider(Arc::new(MyBank::new()))]
}

impl Provider for MyBank {
    fn code(&self) -> &'static str { "my_bank" }
    fn description(&self) -> &'static str { "Cards of My Bank" }
    fn pay<'a>(&'a self, database: &'a Database, ask: &'a Ask) -> Answering<'a, Answer> { /* ... */ }
    fn find<'a>(&'a self, database: &'a Database, ask: &'a Ask) -> Answering<'a, Option<Answer>> { /* ... */ }
}
```

| Function | Rule |
|---|---|
| `pay` | Sends `ask.key` to the provider as its idempotency key. The same key MUST NOT pay twice, also if both requests arrive at the same moment |
| `find` | What became of the payment with this key. `None` only if the provider has never heard of it. Many providers forget an idempotency key after a day, so search for something that they keep, such as a field of the payment with the key |

| Answer | When |
|---|---|
| `Approved { reference, amount }` | The provider holds this amount for the shop |
| `Declined { reference, reason }` | It is certain that no money was taken, and that none will be |
| `Waiting { reference, url }` | The buyer must do something, or the provider needs more time |
| an error | Everything else. The shop asks again |

- A reference has 1 to 200 characters, stays the same for a payment, and belongs to one payment only.
- A `url` begins with `https://`.
- A wrong answer counts as no answer, and the log says why.
- Two providers with the same code fail each request, and the log names the second module.
