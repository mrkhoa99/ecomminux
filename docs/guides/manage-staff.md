# Manage staff

Staff sign in with an email address and a password. A **role** is a name for some permissions, such as "Marketing". This guide shows how an owner adds a
colleague who can only change promotions and coupon codes. All requests are below `/v1/admin/access`.

## The first owner

A new shop has no staff and cannot send emails yet. So the operator does this at the command line:

```bash
cargo run -p hello -- add-owner --name "Olga" --email olga@example.com
```

It prints the ID and a **code**, which works for an hour. Olga chooses her password with it, and is signed in:

```bash
curl -X PUT http://127.0.0.1:4000/v1/admin/access/password -H "Content-Type: application/json" \
  -d '{"code": "...", "password": "at least 12 characters"}'
```

The answer has a `session`. Send it with each request: `Authorization: Bearer ecomminux_staff_...`. It works for 12 hours.

Then [set up the emails](send-emails.md), with `email.staff_link` too. That is the page where staff choose a password.

## Add a colleague

```bash
admin() {
  curl -X "$1" "http://127.0.0.1:4000/v1/admin/access/$2" -H "Authorization: Bearer $SESSION" \
    -H "Idempotency-Key: $(uuidgen)" -H "Content-Type: application/json" -d "$3"
}
admin POST roles '{"name": "Marketing", "permissions": ["promotion.view", "promotion.edit"]}'
admin POST staff '{"name": "Anna", "email": "anna@example.com", "roles": ["2"]}'
```

`GET /permissions` lists all permissions, and the answer of the first request is the ID of the role. Anna gets an email with a link that works for 3 days, and
chooses a password. She can change a coupon code, and everything else is refused with 403.

`promotion.edit` covers adding, changing and ending promotions and codes. There is no permission for only one of these.

## All requests

| Request | What it does |
|---|---|
| `POST /sessions` | Signs in with `email` and `password`, and with the `device` of an [earlier answer](#know-the-device-again) |
| `DELETE /sessions` | Signs out on this device |
| `GET /me` | Who am I, and what may I do? A website can hide the rest |
| `POST /password-resets` | Sends a link for a new password to `email`. It works for an hour |
| `PUT /password` | Chooses a password with a `code` |
| `GET /staff`, `POST /staff` | Lists staff, or adds somebody |
| `PATCH /staff/{staff}` | Changes the `name` or the `email` |
| `POST /staff/{staff}/invitation` | Sends the invitation again. The one before ends |
| `PUT` or `DELETE /staff/{caller}/roles/{role}` | Gives or takes a role |
| `POST /staff/{caller}/switch-off` or `/switch-on` | Ends all sign-ins at once, and stops the agents of this person |
| `GET /roles`, `POST /roles` | Lists or adds roles |
| `PUT /roles/{role}`, `DELETE /roles/{role}` | Changes a role for everybody who has it, or removes it |

Everything from `GET /staff` on needs `access.manage`. Requests that change something need an `Idempotency-Key`, except those whose answer has a secret:
`/sessions` and `/password`. `POST /password-resets` also needs the header `Visitor`, as for [customers](sign-in-customers.md).

## When somebody cannot sign in

- **They have forgotten the password:** they ask for a link with `POST /password-resets`, up to 3 times in an hour.
- **10 wrong passwords in a row** block the account for 15 minutes, except on [known devices](#know-the-device-again). A new password ends the block. The [log has a warning](open-to-the-internet.md#see-attacks-on-sign-ins).
- **They were staff before the platform had a sign-in:** give them an address with `PATCH /staff/{staff}`, and send the invitation.
- **Emails do not work, or the only owner is locked out:** the operator prints a new code.

```bash
cargo run -p hello -- staff-code --email olga@example.com
cargo run -p hello -- staff-code --id 1 --email new@example.com   # also changes the address
```

## Know the device again

A stranger who knows an email address could block the account with wrong passwords, again and again. A known device is not blocked by them. For this, the website of the
staff saves the text in `device`, which is in the answer after a sign-in or a new password:

- Send it as `device` with the next `email` and `password` on this device. Keep it when somebody signs out.
- Keep one for each email address, because two people can share a browser.
- Keep it where scripts of others cannot read it, such as in a cookie with `HttpOnly` and `Secure`. It allows nothing without the password.
- An answer has a `device` only if it is new. After a new password, it is there also if a [step](add-a-sign-in-step.md) is still open. If you never send one, signing in works, but a stranger can block the account.

The last 5 devices of a person are known, for a year. A new password and switching somebody off forget them all. A known device has 10 tries of its own in 15 minutes.

## Rules

- Nobody can give a permission that they do not have. For the same reason, nobody can change the address of somebody who may do more than they, or invite them.
- Only an owner can change an owner, and the last active owner stays.
- **`email.edit_server` is as strong as being an owner.** Whoever has it can send the codes of everybody to another place.
- Staff are never deleted, only switched off, because the audit record names them.
- A customer and a staff member with the same address are two accounts.
- Signing in from outside your office depends on your proxy, see [Close the management](open-to-the-internet.md#close-the-management).
- A shop can ask for more than a password, see [Ask staff for a code from their phone](ask-for-a-code-from-the-phone.md).
- A developer can add other steps and rules, see [Make the sign-in of staff stricter](add-a-sign-in-step.md).
