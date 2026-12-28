# Sign in customers

A shopper can register, sign in on several devices, and choose a new password. This guide is for developers of storefronts, and of the
module that sends messages.

**1. Register:**

```bash
curl -X POST http://127.0.0.1:4000/v1/customer/accounts -H "Content-Type: application/json" \
  -d '{"name": "Anna", "email": "anna@example.com", "password": "correct horse"}'
```

```json
{"customer": "1", "session": "ecomminux_customer_...", "expires_at": "2027-03-28T10:00:00Z"}
```

The customer is signed in now. The text in `session` is a secret, and it is shown only once.

**2. Send it with every request**, instead of the header `Visitor`:

```bash
curl -H "Authorization: Bearer $SESSION" http://127.0.0.1:4000/v1/customer/me
curl -H "Authorization: Bearer $SESSION" http://127.0.0.1:4000/v1/cart/channels/1
```

The cart and the orders now belong to the customer, and are the same on each device.

**3. Sign in and out:**

```bash
curl -X POST http://127.0.0.1:4000/v1/customer/sessions -H "Content-Type: application/json" \
  -d '{"email": "anna@example.com", "password": "correct horse"}'
curl -X DELETE http://127.0.0.1:4000/v1/customer/sessions -H "Authorization: Bearer $SESSION" \
  -H "Content-Type: application/json" -d '{}'
```

**4. Reset a password.** The customer gets a message with a link to your storefront. The link has a code, which you send with the new password:

```bash
curl -X POST http://127.0.0.1:4000/v1/customer/password-resets -H "Visitor: $GUEST" -H "Idempotency-Key: reset-1" \
  -H "Content-Type: application/json" -d '{"email": "anna@example.com", "channel": "1"}'
curl -X PUT http://127.0.0.1:4000/v1/customer/password -H "Content-Type: application/json" \
  -d '{"code": "...", "password": "another password"}'
```

The second answer is a new session. All others of this customer have ended. **Until you have [set up emails](send-emails.md), nobody gets a code.**

All requests and errors are in the [contract](../../specs/056-customer-accounts/contracts/http.md).

## Rules for a storefront

- **Keep the session where scripts of the page cannot read it**, such as on your server or in a cookie with `HttpOnly`, `Secure` and `SameSite=Lax`.
- After 401 `unknown_caller`, the session has ended. Forget it, and show the page for signing in.
- The answer for a reset is always the same. Write "If there is an account, you will get a message".
- Keep the header `Visitor` of a guest who signs in. Their cart and their orders still belong to it, until both carts can be joined.
- Do not put the code into the address of another website, and do not load anything from other websites on that page.

## Send the messages

The module `email` does it, see [Send emails](send-emails.md). Without it, the log says so, and the job is in `ecomminux jobs list`. For another way, such as an
SMS, leave it out, and bring your own module with a [replacement](replace-a-service.md) for `customer.messenger`:

```rust
impl Messenger for Emails {
    fn reset_password<'a>(&'a self, database: &'a Database, message: &'a ResetMessage) -> Sending<'a> {
        Box::pin(async move {
            // `message.channel` says which website and language. `message.code` belongs into the link.
            self.send(&message.email, &text(message)).await
                .map_err(|_| CommandError::Temporary(Temporary::Outside))
        })
    }
}
```

It runs in a job, so it may ask another company, and an error means that it is asked again. Never write the message to a log.

## In a module

```rust
if let Some(customer) = tx.caller().customer_id() {
    // Somebody who is signed in.
}
```

- A customer never has a permission. "Is this order yours?" is a check of your module.
- **An email address is not proven.** Do not show something to a customer only because the address is the same.

## Good to know

- After 10 wrong passwords in a row, an account is blocked for 15 minutes. Choosing a new password opens it.
- An address gets at most 3 messages in an hour, and a code works for an hour.
- A sign-in ends after 90 days.
- Passwords are saved as Argon2id hashes. Each check needs 19 MB of memory for a moment, and at most 4 run at once in each copy of the program.
