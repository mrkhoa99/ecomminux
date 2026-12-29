# Add a setting

A **setting** is a value that staff can change without a developer and without a restart, such as the address that sends emails. A
**secret** is a password or a key: staff can save it, but nobody can read it again.

**1. Declare it** in your module:

```rust
use setting::api::{Secret, Setting, add_settings};

pub const SENDER: Setting<String> = Setting::text(
    "email.sender",
    "The address that sends the emails",
    "", // the default
    |text| text.contains('@'),
    "Enter an email address",
)
.also_for(&["catalog.channel", "catalog.market"]);

pub const PASSWORD: Secret =
    Secret::new("email.password", "The password of the mail server", "ECOMMINUX_EMAIL_PASSWORD")
        .also_for(&["catalog.channel", "catalog.market"]);
```

There are also `Setting::yes_no`, `Setting::number` with the smallest and largest number, and `Setting::word` for one of several words.

Say who can have a value. This works for a `Secret` too:

| | Whole shop | Example |
|---|---|---|
| nothing | yes, and nobody else | How long a file is kept |
| `.also_for(&["catalog.channel", "catalog.market"])` | yes, and each channel and market can have another one | The sender of the emails |
| `.only_for(&["catalog.channel"])` | no, each channel has its own one or the default | A logo |
| `.only_in(&[("catalog.channel", 3)])` | no, only channel 3 | A gift service in one country |

`only_in` has IDs in the code, and they can be different in another database, such as the one for tests. So use it only in your own project.

A wrong name or default is an error of the compiler.

**Could somebody get more permissions with it?** For example, codes for passwords go through the mail server. Then ask for a permission besides `setting.edit`:
`.also_needs(&EDIT_SERVER)`.

**2. Add it**, and name `setting` in `needs()`:

```rust
fn hooks(&self) -> Vec<Hook> {
    vec![add_settings(vec![SENDER.declared(), PASSWORD.declared()])]
}
```

**3. Use it:**

```rust
let places = [("catalog.channel", channel), ("catalog.market", market)];
let sender = SENDER.get(database, &places).await?;
let password = PASSWORD.get(database, &places).await?; // None if it is not set
```

In a command, use `SENDER.get_in(tx, &places)`. The value of the first place counts, then the one of the shop, and then the default.

## Change one

You need a key with `setting.view` and `setting.edit`. The list names another permission in `also_needs`, if a setting has one:

```bash
curl -H "Authorization: Bearer $KEY" http://127.0.0.1:4000/v1/admin/setting/settings
curl -X PUT http://127.0.0.1:4000/v1/admin/setting/settings/email.sender \
  -H "Authorization: Bearer $KEY" -H "Idempotency-Key: sender-1" -H "Content-Type: application/json" \
  -d '{"place": "catalog.channel:1", "value": "shop@example.com"}'
```

It counts for everything that starts afterwards. To change it again, send the `version` that you have read.

## Save a password

The operator needs a key once, see [Encrypt a secret](encrypt-a-secret.md). Then staff send the password, without an `Idempotency-Key`:

```bash
curl -X PUT http://127.0.0.1:4000/v1/admin/setting/secrets/email.password \
  -H "Authorization: Bearer $KEY" -H "Content-Type: application/json" -d '{"value": "..."}'
```

For one channel, add `"place": "catalog.channel:1"`. All others keep the password of their market or of the shop. It counts at once. The list says whether it is set, but never shows it.

An operator can set the variable of the secret instead, here `ECOMMINUX_EMAIL_PASSWORD`. It wins over all saved ones, also those of channels, staff cannot change it, and a new
value needs a restart. In Magento, `env.php` does the same.

## Rules

- **A password is always a `Secret`.** Everything else can be read in the database, in its backups, and by staff with `setting.view`.
- **`setting.edit` is only for people whom you trust.** Without `also_needs`, they could send the password of another company to their own server.
- An empty default means "not set yet". Say clearly what is missing when your module needs it.
- If you allow fewer places later, the values of the others do not count any more. Staff still see them, and can remove them.
- Do not change the name later, or the saved values are lost. If the type changes, values that do not fit are ignored, and the log says so.
- Do not keep a value in memory. Another copy of the program would not notice a change.
