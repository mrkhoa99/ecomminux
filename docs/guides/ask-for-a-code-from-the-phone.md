# Ask staff for a code from their phone

After the password, staff enter 6 digits from an app on their phone. So a stolen password is not enough. Any app for time-based codes works, such as Google
Authenticator, Microsoft Authenticator or 1Password. The module is `second_step`, and all requests are below `/v1/admin/second_step`.

It needs a [key for encryption](encrypt-a-secret.md#set-the-key).

## Decide who needs it

| `second_step.needed_for` | Who enters a code |
|---|---|
| `nobody` | Nobody, also not those who have a phone |
| `free` | Those who have set up a phone. This is the default |
| `roles` | Also everybody with a role from `second_step.roles`, such as `1,3`. The role 1 is the owner |
| `everybody` | All staff |

```bash
curl -X PUT http://127.0.0.1:4000/v1/admin/setting/settings/second_step.needed_for -H "Authorization: Bearer $SESSION" \
  -H "Idempotency-Key: $(uuidgen)" -H "Content-Type: application/json" -d '{"value": "everybody"}'
```

This needs `setting.edit` and `second_step.manage`. It counts from the next sign-in of each person. **To make it count at once,** also ask people to sign out. A sign-in
ends after 12 hours in any case. `second_step.shop_name` is the name that the app shows.

## Set up a phone

1. `POST /setups` with `{}` gives a `secret`, a `url` and 10 `spare_codes`. The website shows the `url` as a picture (QR code). Without a camera, people type the `secret`.
2. The app shows 6 digits. `PUT /phone` with `{"code": "123456"}`. Only now does the phone count.
3. Keep the spare codes somewhere else than on the phone. Each one works once instead of the 6 digits. They are shown only this one time.

To change the phone, send a code of the old one with step 1: `{"code": "123456"}`. `DELETE /phone` needs a code too. `GET /phone` says how many spare codes are left.

**Do it soon after the invitation.** Until then, whoever has the password of a person can sign in, and could set up their own phone.

## Sign in

The answer to the password has `"step": "phone_code"` and a `continue` text. The website asks for the digits, and sends both to
`POST /v1/admin/access/sessions/steps`, see [Make the sign-in of staff stricter](add-a-sign-in-step.md#add-a-step).

If a person needs a phone and has none, the website sets it up at this moment: `POST /setups` with `{"continue": "ecomminux_step_..."}` gives the picture, and the
first code is the answer to the step. If this request gives 409, there is a phone already, so ask only for the code. All of it must be done within 5 minutes.

## If the phone is lost

1. Use a spare code, then set up the new phone.
2. Or a colleague removes the old one: `DELETE /staff/{staff}/phone`. They need `access.manage`, and every permission of that person.
3. Or the operator does it. This works for the only owner, too:

```bash
ecomminux remove-phone --email olga@example.com    # in your own project: cargo run -- remove-phone ...
```

**Make sure that it is really this person who asks.** A thief who has the password would ask the same.

## Rules

- Each code works once. The one before and the one after count too, so the clock of a phone can be 30 seconds wrong. The clock of the server must be right.
- 10 wrong passwords or codes in a row block the account for 15 minutes, except on [known devices](manage-staff.md#know-the-device-again). Each of those has 10 tries of its own.
- While the account is blocked, nobody can change or remove its phone, also on a known device.
- **Before you remove an old key for encryption,** run `ecomminux encrypt-phones`, or all phones stop working. Spare codes need no key.
- Apps and agents have access keys, and no second step.
- It does not help if somebody types the password and the code into a false website. For that, a shop needs hardware keys, which can be a step of another module.
