# HTTP Contract: Settings

`GET /v1/admin/setting/settings`, with `setting.view`:

```json
{"settings": [
  {"name": "email.sender", "description": "...", "form": "text", "words": [], "shop": true, "places": ["catalog.channel"], "only_in": [], "default": "",
   "values": [{"id": "1", "place": "catalog.channel:1", "value": "shop@example.com", "version": "7"}],
   "variable": null, "source": null},
  {"name": "email.password", "description": "...", "form": "secret", "words": [], "shop": true, "places": [], "only_in": [], "default": null,
   "values": [{"id": "2", "place": null, "value": null, "version": "8"}], "variable": "ECOMMINUX_EMAIL_PASSWORD", "source": "database"}
]}
```

`form` is `yes_no`, `number`, `text`, `word` or `secret`. A value is always text. `source` says where a secret is: `environment`, `database`, or null if it is not set.

`shop` says whether the whole shop can have a value, and `places` which kinds of records can. If `only_in` is not empty, only those can.

| Request, with `setting.edit` | Body | Answer |
|---|---|---|
| `PUT /v1/admin/setting/settings/{name}` | `value`, and `place` for one place. `version` if there is a value here already | `{"version": "8"}` |
| `DELETE /v1/admin/setting/settings/{name}` | `version`, and `place`. Also for a secret | `null` |
| `PUT /v1/admin/setting/secrets/{name}`, without `Idempotency-Key` | `value`, and `place` for one place. `version` if there is one here already | `{"version": "9"}` |
| `POST /v1/admin/setting/secrets/encrypt-again` | `{}` | `{"count": 1}`, how many had another key |

| Problem | Status |
|---|---|
| The value is not allowed, or a secret is sent to `/settings` | 422 `value` `invalid` |
| The setting has no value for this place, or none for the whole shop | 422 `place` `invalid` |
| Somebody else has changed it, the secret comes from the environment, or a key is missing | 409 |
| There is no such setting | 404 |
