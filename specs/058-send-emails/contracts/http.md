# HTTP Contract: Send emails

`POST /v1/admin/email/trials`, with `email.send_trial` and an `Idempotency-Key`:

```json
{"channel": "eu_web"}
```

Without `channel`, it uses the settings of the whole shop. The email for a new password goes to `email.sender`, with a link that does not work. The answer is `null`.

| Problem | Status |
|---|---|
| A setting is missing | 422, with the name of the setting and `required` |
| The server cannot be reached, or refuses something | 422 `email.server` `failed`, with the reason |
| The channel is closed or does not exist | 404 |

The settings are at `/v1/admin/setting/settings`, and the password at `/v1/admin/setting/secrets/email.password`.
