# Add a payment provider

A payment provider is a company that takes the money, such as Stripe or PayPal. This guide adds one to the default project, without a change
to the module `payment`. You need Rust 1.94 or newer.

The example answers by itself, so that you can try it. In yours, `pay` and `find` call the company.

**1. Write the module** in `shop/src/my_bank.rs`:

```rust
use std::sync::Arc;

use ecomminux_kernel::Module;
use ecomminux_kernel::command::Database;
use ecomminux_kernel::hook::Hook;
use payment::api::{Answer, Answering, Ask, Provider, add_provider};

pub(crate) struct MyBankModule;

impl Module for MyBankModule {
    fn name(&self) -> &'static str {
        "my_bank"
    }
    fn needs(&self) -> &'static [&'static str] {
        &["payment"]
    }
    fn hooks(&self) -> Vec<Hook> {
        vec![add_provider(Arc::new(MyBank))]
    }
}

struct MyBank;

fn approved(ask: &Ask) -> Answer {
    Answer::Approved {
        reference: format!("my-{}", ask.key),
        amount: ask.amount,
    }
}

impl Provider for MyBank {
    fn code(&self) -> &'static str {
        "my_bank"
    }
    fn description(&self) -> &'static str {
        "Cards of My Bank"
    }
    /// Delete this function when it takes real money.
    fn is_test(&self) -> bool {
        true
    }
    fn pay<'a>(&'a self, _: &'a Database, ask: &'a Ask) -> Answering<'a, Answer> {
        Box::pin(async move { Ok(approved(ask)) })
    }
    fn find<'a>(&'a self, _: &'a Database, ask: &'a Ask) -> Answering<'a, Option<Answer>> {
        Box::pin(async move { Ok(Some(approved(ask))) })
    }
}
```

**2. Add the framework** to `[dependencies]` in `shop/Cargo.toml`:

```toml
ecomminux-kernel.workspace = true
```

**3. Add it to the project** in `shop/src/main.rs`: `mod my_bank;` at the top, and `Box::new(my_bank::MyBankModule),` at the end of the list.

**4. Try it.** Start the shop, and use `my_bank` as in [Take payments](take-payments.md).

## The rules for money

- **Send `ask.key` as the idempotency key** of the company. The shop can ask twice after a crash, and the buyer must pay once.
- **Only say `Declined` if it is certain.** No answer, an error 500 or an answer that you cannot read is an error:
  `CommandError::Temporary(Temporary::Outside)`. The shop then asks `find`.
- **`find` gives `None` only if the company has never heard of the payment.** The shop then sends it again. Many companies forget an idempotency
  key after a day, so save the key in a field of the payment there, and search for that.
- **Give back the amount that the company has approved**, and not `ask.amount`. Some companies count in other units for some currencies. The shop
  compares both.
- **Never show a suspicion of fraud.** Use the reason `Declined` for it, because everything else helps the thief.
- **Never write the token or the answer of the company to a log.**

## Notices of the company

Most companies send a message when something happens to a payment. With it, the shop knows the result at once, and not only when it asks again. Add this to your
`Provider`:

```rust
    fn notice(&self, message: &Message) -> Notice {
        let signature = message.header("my-bank-signature");
        if !self.is_genuine(signature, message.body()) {
            return Notice::NotGenuine;
        }
        match read_reference(message.body()) {
            Some(reference) => Notice::About(vec![About::Reference(reference)]),
            // Something else has happened, such as a payout.
            None => Notice::About(Vec::new()),
        }
    }
```

Then enter `https://<your shop>/v1/payment/notices/my_bank` on the website of the company.

- **Check the signature first**, as the company describes it. It is made for the exact bytes, so do not read the JSON before. Use the function of a library that
  compares in constant time, such as `verify_slice` of the crate `hmac`.
- **Only name the payment.** The shop calls `find` a moment later, and only this answer counts. So late, repeated and mixed notices need no care.
- Use `About::Key` if the company sends back `ask.key`, because it also works before the shop knows the reference.
- Do not ask anybody in `notice`. The company waits only some seconds.
- A notice about a payment that the shop does not know is accepted, or the company would send it again for days.

## Refunds, and money that is held

Without this, the shop refuses refunds for your provider. Add it to your `Provider`:

```rust
    fn can_refund(&self) -> bool {
        true
    }

    fn move_money<'a>(&'a self, _: &'a Database, ask: &'a MoveAsk) -> Answering<'a, MoveAnswer> {
        Box::pin(async move {
            // Send `ask.key` as the idempotency key, with `ask.payment_reference` and `ask.amount`.
            // `ask.kind` is `Refund`, `Capture` or `Release`.
        })
    }

    fn find_move<'a>(&'a self, _: &'a Database, ask: &'a MoveAsk) -> Answering<'a, Option<MoveAnswer>> {
        Box::pin(async move { /* What became of `ask.key`? */ })
    }
```

- The rules for money above are the same here: one key moves money once, and only certain answers are answers.
- `MoveAnswer::Done` is right as soon as the company has accepted it for certain. Do not wait for the bank of the buyer.
- `MoveAnswer::Refused` lets staff try again, with a new key. If you are not certain, return an error.
- If the company only holds the money first, let `holds_first` return `true`. Then `Answer::Approved` means "held", and staff
  [take it later](refund-a-payment.md#take-money-that-is-held). If the order is cancelled, `move_money` gets `MoveKind::Release`: let all of the money go. Answer
  `Done` too if the company does not hold it any more by itself, and `Refused` only if it still holds it or has taken it.

## Payments that come later

If no company takes the money, such as for a check, add this to your `Provider`. Staff then mark it as received, see [Pay later](pay-later.md):

```rust
    fn later(&self) -> Option<Later> {
        Some(Later::Transfer)
    }
```

`Later::Transfer` waits for the money and has a last day. With `Later::OnDelivery`, the shop sends the goods first. Nobody calls `pay` and `find` then.

## Good to know

- After 20 seconds, the shop stops waiting. It asks again later.
- If the buyer must confirm the payment, answer `Waiting` with the `url` of the company. A payment that nobody confirms must be declined after a while.
- The code is saved with each payment, so do not change it later.
- Keep the password of the company in an environment variable, and read it when the first payment comes.

The whole contract is in [Contract for modules](../../specs/044-payment-providers/contracts/modules.md).

## For modules that need a payment

`payment::api::start` saves a payment together with your change, and `payment::api::settle` asks the provider afterwards. Follow
`payment.payment` in the [change log](follow-changes.md) for the result.
