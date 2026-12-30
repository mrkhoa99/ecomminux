# Sign in customers

A shopper can register, sign in on several devices, and choose a new password. This guide is for developers of storefronts, and of the
module that sends messages.

**1. Register:**

```bash
curl -X POST http://127.0.0.1:4000/v1/customer/accounts -H "Content-Type: application/json" \
  -d '{"name": "Anna", "email": "anna@example.com", "password": "correct horse"}'
```

```json
{"customer": "1", "session": "ecomminux_customer_...", "device": "ecomminux_customer_device_...", "expires_at": "2027-03-28T10:00:00Z"}
```

The customer is signed in now. The texts in `session` and `device` are secrets, and they are shown only once. Save both, see [Know the device again](#know-the-device-again).

**2. Send it with every request**, instead of the header `Visitor`:

```bash
curl -H "Authorization: Bearer $SESSION" http://127.0.0.1:4000/v1/customer/me
curl -H "Authorization: Bearer $SESSION" http://127.0.0.1:4000/v1/cart/channels/eu_web
```

The cart and the orders now belong to the customer, and are the same on each device.

**3. Sign in and out:**

```bash
curl -X POST http://127.0.0.1:4000/v1/customer/sessions -H "Visitor: $GUEST" -H "Content-Type: application/json" \
  -d '{"email": "anna@example.com", "password": "correct horse", "device": "ecomminux_customer_device_..."}'
curl -X DELETE http://127.0.0.1:4000/v1/customer/sessions -H "Authorization: Bearer $SESSION" \
  -H "Content-Type: application/json" -d '{}'
```

**4. Reset a password.** The customer gets a message with a link to your storefront. The link has a code, which you send with the new password:

```bash
curl -X POST http://127.0.0.1:4000/v1/customer/password-resets -H "Visitor: $GUEST" -H "Idempotency-Key: reset-1" \
  -H "Content-Type: application/json" -d '{"email": "anna@example.com", "channel": "eu_web"}'
curl -X PUT http://127.0.0.1:4000/v1/customer/password -H "Content-Type: application/json" \
  -d '{"code": "...", "password": "another password"}'
```

The second answer is a new session. All others of this customer have ended. **Until you have [set up emails](send-emails.md), nobody gets a code.**

All requests and errors are in the [contract](../../specs/056-customer-accounts/contracts/http.md).

## Change the own details

All of these need the session of the customer:

```bash
curl -X PUT http://127.0.0.1:4000/v1/customer/me -H "Authorization: Bearer $SESSION" \
  -H "Idempotency-Key: name-1" -H "Content-Type: application/json" -d '{"name": "Anna Example"}'
curl -X PUT http://127.0.0.1:4000/v1/customer/me/password -H "Authorization: Bearer $SESSION" \
  -H "Content-Type: application/json" -d '{"password": "correct horse", "new_password": "another password"}'
```

- **The name** changes at once. Orders and invoices keep the old one.
- **The password** needs the one until now. The answer has a new `session` and `device`, as after signing in. Save both, because all old ones have ended, also on this device.

**A new email address** counts after the customer has opened a link:

```bash
curl -X POST http://127.0.0.1:4000/v1/customer/me/email-changes -H "Authorization: Bearer $SESSION" \
  -H "Content-Type: application/json" -d '{"email": "anna@example.org", "password": "correct horse", "channel": "eu_web"}'
curl -X PUT http://127.0.0.1:4000/v1/customer/me/email -H "Authorization: Bearer $SESSION" \
  -H "Idempotency-Key: email-1" -H "Content-Type: application/json" -d '{"code": "..."}'
```

1. The new address gets the link, which works once and for an hour. The old address gets a warning. Until the second request, the old address counts.
2. The page of the link sends the code. **The customer must be signed in there**, with the old address. If not, let them sign in first, and keep the code meanwhile. So a stranger
   who gets the link after a typing mistake can do nothing with it.

- Write "You will get a message at the new address". If somebody has an account with it already, the answer is the same, but no link is sent.
- Asking again makes the earlier link useless. A customer can ask 3 times in an hour.
- A new password stops a change that is not confirmed. This is what the warning tells the customer to do.
- For the password, you can send `device` too, see [Know the device again](#know-the-device-again).
- Set `email.confirm_link` first, see [Send emails](send-emails.md).

All requests and errors are in the [contract](../../specs/089-own-details/contracts/http.md).

## Rules for a storefront

- **Keep the session where scripts of the page cannot read it**, such as on your server or in a cookie with `HttpOnly`, `Secure` and `SameSite=Lax`.
- After 401 `unknown_caller`, the session has ended. Forget it, and show the page for signing in.
- The answer for a reset is always the same. Write "If there is an account, you will get a message".
- **Send the header `Visitor` when a guest registers, signs in or chooses a new password.** Then their cart comes along, see below.
- Keep the text of this visitor. The orders of a guest still belong to it.
- Do not put the code into the address of another website, and do not load anything from other websites on that page.

## The cart of a guest

When a guest signs in, their cart joins the one of the customer:

- The lines of the customer come first, and then those of the guest.
- If both have the same variant, **the larger number counts, and not the sum**. So 2 and 3 are 3.
- A cart has at most 100 lines. What does not fit stays with the guest.
- An address, a shipping method and coupon codes come along too. What the guest has chosen replaces the older choice.

Afterwards the prices are those of the customer, see [Customer groups](customer-groups.md). So show the cart again before they pay.

Your own module can do the same for what belongs to a guest, such as a wish list. Its function runs in the transaction of the sign-in, so an error there stops the
sign-in:

```rust
fn hooks(&self) -> Vec<Hook> {
    vec![when_guest_signs_in(move_wishes)]
}

fn move_wishes<'a>(tx: &'a mut Tx, signed_in: &'a GuestSignedIn) -> Moving<'a> {
    // Give the rows of `signed_in.guest` to `signed_in.owner`.
    Box::pin(async move { store::move_wishes(tx.db(), &signed_in.guest, &signed_in.owner).await })
}
```

## Save addresses

A customer can save up to 50 addresses. The first one is the **usual** one, which comes first in the list. `"usual": true` makes another one it:

```bash
curl -X POST http://127.0.0.1:4000/v1/customer/addresses -H "Authorization: Bearer $SESSION" \
  -H "Idempotency-Key: address-1" -H "Content-Type: application/json" \
  -d '{"address": {"name": "Anna Example", "street": "1 Long Road", "city": "Paris", "postcode": "75001", "country": "FR"}}'
curl http://127.0.0.1:4000/v1/customer/addresses -H "Authorization: Bearer $SESSION"
```

`PUT /v1/customer/addresses/1` replaces one, with its `version`, and `DELETE` removes it.

At the checkout, fill in the usual address and offer the others. Then send the chosen one as if somebody had typed it:

1. `country` and `postcode` to the [checkout](show-totals.md), and show the total.
2. The other fields to the [order](place-an-order.md). They have the same names there.

The order keeps its own copy. So a customer can change or delete an address without changing old orders.

All requests and errors are in the [contract](../../specs/062-customer-addresses/contracts/http.md).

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
    // Also `confirm_email`, with a code for the new address, and `warn_old_email`, without one.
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
- If your module keeps something for customers, add it to the [export and the deletion](delete-or-export-a-customer.md#in-a-module).
- **An email address is not proven.** Do not show something to a customer only because the address is the same.

## Know the device again

After 10 wrong passwords, an account is blocked for 15 minutes. So a stranger who knows an email address could keep a customer out. A known device
is not blocked by strangers. For this, save the text in `device`:

- Send it as `device` with the next `email` and `password` on this device. Keep it when somebody signs out.
- Keep one for each email address, because two people can share a browser.
- Keep it where scripts of others cannot read it, such as in a cookie with `HttpOnly` and `Secure`. It allows nothing without the password.
- An answer has a `device` only if it is new. If you never send one, signing in works, but a stranger can block the account.

The last 5 devices of a customer are known, for a year. A new password forgets them all, and makes this device known. So a customer with a new device can always
get in with a link from an email.

## Without the module

The framework keeps no list of sessions. It asks the module before each command of a customer. Without the module, with an error, or
without an answer in time, the customer is refused, and visitors can still shop.

A project can sign customers in with another system instead. Its module gives `Sessions`:

```rust
impl Module for OwnAccounts {
    fn sessions(&self) -> Option<Arc<dyn Sessions>> { Some(Arc::new(Desk)) }
}
```

- Make the text of a session with `random_text(SESSION_START)`, and save only its `fingerprint`.
- `Sessions::is_open` runs in the transaction of the command. It must not change anything, and it must ask again each time.
- It should take a shared lock for the customer, and deleting an account the exclusive one, so that no running request leaves something behind.
- To end the session of a request, delete the one with `tx.caller().session_id()`.
- A project has one such module at most. Two stop the start.

## Update from a version before spec 071

Stop **all** copies of the old version, and start the new one. Customers stay signed in. In your own code, `Tx::start_session`,
`Tx::end_session` and `Tx::end_sessions` do not exist any more.

## Good to know

- After 10 wrong passwords in a row, an account is blocked for 15 minutes, except on [known devices](#know-the-device-again). Each of those has 10 tries of its own. Choosing a new
  password opens the account.
- An address gets at most 3 messages in an hour, and a code works for an hour.
- A sign-in ends after 90 days.
- Passwords are saved as Argon2id hashes. Each check needs 19 MB of memory for a moment, and at most 4 run at once in each copy of the program.
