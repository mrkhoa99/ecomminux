# Contract: File storage, for clients

## Send a file

`POST /v1/<module>/files/<kind>`, such as `/v1/admin/people/files/photo`. The body is the file itself.

```bash
curl -X POST http://127.0.0.1:4000/v1/admin/people/files/photo \
  -H "Authorization: Bearer $KEY" -H "File-Name: anna.jpg" --data-binary @anna.jpg
```

```json
{ "id": "12", "name": "anna.jpg", "type": "image/jpeg", "size": "48213" }
```

- `File-Name` is written like a part of an address, so `é` is `%C3%A9`.
- The `Content-Type` of the request is ignored. The platform looks at the content.
- `Idempotency-Key` is refused. After a lost answer, send the file again. The first copy is removed after a day.
- Then send the ID in a normal change, within a day.

| Status | Code | When |
|---|---|---|
| 401, 403 | as everywhere | No valid key, or no permission. Checked before the file is read |
| 408 | `too_slow` | No bytes for 30 seconds, or more than one hour in total |
| 413 | `file_too_large` | More than the kind allows. The answer says how much is allowed |
| 400 | `unreadable_body` | The connection ended before the whole file arrived |
| 422 | `invalid_input` | Empty, a wrong type, or a name that is not valid |
| 503 | as everywhere | The storage does not answer, or too many files are being sent. Try again |

## Read a file

`GET /files/<key>`. Modules give this address in their answers. `HEAD` and parts of a file (`Range`) work too.

| | Public | Private |
|---|---|---|
| Who | Anybody, after a command has used it | Whom the module allows |
| `Cache-Control` | `public, max-age=31536000, immutable` | `no-store` |

- An unknown file, one that was never used, and one that the caller may not read all give the same 404.
- A part that the file does not have gives 416 `wrong_range`.
- Images, MP3 and MP4 can be shown in a page. Everything else is downloaded.
- The address has no version, because it is also used in pages, emails and other shops' feeds.
