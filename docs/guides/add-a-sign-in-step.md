# Make the sign-in of staff stricter

This guide is for developers. A module can add a **step** after the password, such as a code from a phone, and **rules** that refuse a sign-in or a password.
It can only make the sign-in harder: the password and the steps of other modules are always needed, and an error lets nobody in.

## Add a step

```rust
use access::api::{SignInStep, add_step};

struct PhoneCode;

impl SignInStep for PhoneCode {
    fn name(&self) -> &'static str {
        "phone_code"
    }
    /// Has this person set up a phone? Decide it from your own table or setting.
    fn is_needed<'a>(&'a self, database: &'a Database, staff: i64) -> Answering<'a, bool> {
        Box::pin(async move { phones::exists(database, staff).await })
    }
    fn check<'a>(&'a self, database: &'a Database, staff: i64, answer: &'a str) -> Answering<'a, bool> {
        Box::pin(async move { phones::is_right(database, staff, answer).await })
    }
}

impl Module for Phones {
    fn needs(&self) -> &'static [&'static str] { &["access"] }
    fn hooks(&self) -> Vec<Hook> { vec![add_step(Arc::new(PhoneCode))] }
}
```

After the right password, the answer has no `session`:

```json
{"step": "phone_code", "continue": "ecomminux_step_...", "expires_at": "..."}
```

The website asks for the code, and sends it within 5 minutes to `POST /v1/admin/access/sessions/steps`:

```json
{"continue": "ecomminux_step_...", "step": "phone_code", "answer": "123456"}
```

The answer is the next step, or the `session`. The same happens after a new password, because a code from an email shows only who reads the mailbox.

- The platform counts the answers. After 10 wrong passwords or answers, the account is blocked for 15 minutes.
- **An answer that must work only once** is your task: remember it when it was right.
- Both functions run outside of a transaction, so they may ask another company.
- If you remove the module, its step is gone. Nobody is locked out.
- **Think of the lost phone.** The operator can print a new code for the password, but not skip your step.

## Add a rule

```rust
use access::api::{BEFORE_PASSWORD, BEFORE_SIGN_IN, NewPassword, SigningIn};

async fn only_in_the_office(mut checking: Checking<'_, SigningIn>) -> Result<(), CommandError> {
    if !checking.input.sender.is_some_and(is_office) {
        checking.refuse("network", "forbidden", "Sign in at the office");
    }
    Ok(())
}

fn hooks(&self) -> Vec<Hook> {
    vec![Hook::check(&BEFORE_SIGN_IN, only_in_the_office)]
}
```

- `BEFORE_SIGN_IN` runs after the right password and after each step. It has the staff member and the network address.
- **The address is only right if your proxies are named**, see [Open a shop to the internet](open-to-the-internet.md#name-your-proxies). It is `None` if the limits
  for requests are off. Then refuse.
- `BEFORE_PASSWORD` runs before a new password is saved, and has the password itself. Never save it or write it to a log.
- Both are in the transaction, so they must be fast. Do not ask another company there.
- A refusal is in the log with the name of the module, and in the audit record.
