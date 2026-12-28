# Contract for modules: Provider notices

## A provider

```rust
fn notice(&self, message: &Message) -> Notice {
    if !self.is_signed(message.header("my-bank-signature"), message.body()) {
        return Notice::NotGenuine;
    }
    // Read the body.
    Notice::About(vec![About::Reference(reference)])
}
```

- `Notice::NotSupported` is what a provider without this function answers.
- `About::Key` is the key that the shop has sent, and `About::Reference` the name of the payment at the company. Something unknown is not an error.
- The function must not ask anybody. It has only the message.

## An endpoint for messages

`Endpoint::message("/address/{field}", handler)`. The handler gets `Received { database, input, message }`. There is no caller, so the handler must check who has sent it.
