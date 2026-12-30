# Send emails

The shop sends messages, such as the link for a new password, through your mail server. Every company for emails gives you a server, a user and a password for
this (SMTP).

## Set it up

You need a key or a sign-in with `setting.edit`, `email.edit_server` and `email.edit_reset`, and `ECOMMINUX_ENCRYPTION_KEYS` for the password, see [Encrypt a secret](encrypt-a-secret.md).

```bash
set_it() {
  curl -X PUT "http://127.0.0.1:4000/v1/admin/setting/settings/$1" -H "Authorization: Bearer $KEY" \
    -H "Idempotency-Key: $(uuidgen)" -H "Content-Type: application/json" -d "{\"value\": \"$2\"}"
}
set_it email.server smtp.example.com
set_it email.user shop@example.com
set_it email.sender shop@example.com
set_it email.sender_name "My shop"
set_it email.reset_link "https://example.com/password#{code}"
set_it email.confirm_link "https://example.com/email#{code}"
set_it email.staff_link "https://staff.example.com/password#{code}"

curl -X PUT http://127.0.0.1:4000/v1/admin/setting/secrets/email.password \
  -H "Authorization: Bearer $KEY" -H "Content-Type: application/json" -d '{"value": "..."}'
```

| Encryption | `email.encryption` | `email.port` |
|---|---|---|
| The usual one | `starttls` (default) | 587 (default) |
| From the beginning | `tls` | 465 |
| Only for a server in your own network, such as Mailpit | `none` | often 25 or 1025 |

With the first two, nothing is sent without encryption, and the certificate must be valid.

The link is the page of your website where a customer chooses a new password, with `{code}` for the code. After a `#`, the code does not get into the log of your
website. `email.reset_subject` and `email.reset_text` change the words. The text needs `{link}`.

`email.confirm_link` is the page where a signed-in customer confirms a new email address. The words are in `email.confirm_subject` and `email.confirm_text`. The old address gets
a warning with `email.warning_subject` and `email.warning_text`, which has no link. **After an update from a version before spec 089, set `email.confirm_link`.** Until then, customers get only
the warning, and the log says which setting is missing.

`email.staff_link` is the page where staff choose a password, after an invitation or when they have forgotten it. The words are in `email.invitation_subject`,
`email.invitation_text`, `email.staff_reset_subject` and `email.staff_reset_text`. Staff belong to no channel, so only the values of the whole shop count.

## Try it

With a key that has `email.send_trial`:

```bash
curl -X POST http://127.0.0.1:4000/v1/admin/email/trials -H "Authorization: Bearer $KEY" \
  -H "Idempotency-Key: trial-1" -H "Content-Type: application/json" -d '{}'
```

An email goes to the address of the sender. If something is wrong, the answer says what, such as "The mail server refused the user name or the password (535)".
Use a new `Idempotency-Key` for each try. Without a mail server, use [Mailpit](https://mailpit.axllent.org) on your computer.

## Another market or channel

Each setting can have another value there: add `"place": "catalog.channel:3"` or `"catalog.market:2"`, with the ID from the
list of channels or markets. So a French website has a French text, its own sender and
its own link. **If a channel has its own server, also set its user, password, port and encryption.** Otherwise the password of the shop goes to the other server.
Try it with `{"channel": "fr"}`, the code of the channel.

## If an email is not sent

- The shop tries again for about 1.5 hours if the server does not answer, or refuses the password. So you can repair the settings meanwhile.
- If the server refuses the address of the customer for good, it stops.
- `ecomminux jobs list` shows what was given up, and the log says why. Neither has an address of a customer.

## Good to know

- **`email.edit_server` is as strong as being an owner.** The server, its user and password, and all settings for staff need it besides `setting.edit`. Whoever
  changes them could get the code for the password of an owner. Only owners have it at first. Who could change these settings before this version needs it now.
- **`email.edit_reset` opens the accounts of customers.** `email.reset_link` and `email.reset_text` need it besides `setting.edit`, because the code for a new
  password goes through them. Only owners have it at first. Who could change these two before this version needs it now.
- Emails are plain text.
- The email does not have the name of the customer, because anybody can register an address that is not theirs with any name.
- Ask your company for emails how to set SPF, DKIM and DMARC for your domain. Without them, many emails become spam.
