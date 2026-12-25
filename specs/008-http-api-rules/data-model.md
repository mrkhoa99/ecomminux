# Data Model: HTTP API Rules

No new tables.

## Types in `kernel`

| Type | Purpose |
|---|---|
| `Endpoint` | A method, an address, the first version, and the command or read behind it |
| `Read<I>` | What a read gets: the database, the caller and its input |
| `Page<T>` | The records of a page, and the place after the last one |

Rules for an `Endpoint`, checked at the start:

- The address begins with `/` and has parts of lowercase letters, digits, `-` and `_`, or `{field}` parts. Each `{field}` is a field of the input.
- The version is between 1 and the version of the platform's API, which is 1 now.
- No two endpoints have the same method, address and version. `/a/{id}` and `/a/{name}` are the same address.

## From a request to an answer

```text
request
  |- make a request ID
  |- unknown address or method --------------> 404, 405
  |- access key? find the caller ------------> 401 if it does not work
  |- no key: visitor text, or a new visitor
  |- a change
  |    |- a visitor, but it is not public ---> 401
  |    |- no retry key ----------------------> 400
  |    |- a visitor without a text ----------> 400
  |    |- body too large, too slow, not JSON > 413, 408, 400, 415
  |    |- wrong fields ----------------------> 422, with all of them
  |    |- run the command once --------------> 200, or the error of the command
  |- a read
       |- check the permission --------------> 401 or 403
       |- wrong fields ----------------------> 422, with all of them
       |- run it ----------------------------> 200, or an error
```

## Errors

| Code | Status | Meaning |
|---|---|---|
| `unreadable_body` | 400 | The body is not valid JSON |
| `retry_key_required` | 400 | A change needs the header `Idempotency-Key` |
| `retry_key_not_supported` | 400 | This endpoint cannot recognise a repeat |
| `visitor_required` | 400 | A change by a visitor needs the header `Visitor` |
| `unknown_caller` | 401 | The access key does not work |
| `not_allowed` | 403, or 401 for a visitor | The permission is missing |
| `unknown_address` | 404 | There is no such endpoint |
| `not_found` | 404 | There is no such record |
| `wrong_method` | 405 | The address exists, with another method |
| `too_slow` | 408 | The body did not arrive in time |
| `conflict` | 409 | Somebody else changed the record, or its state does not allow this |
| `already_done` | 409 | It was done before, and the saved answer can no longer be read |
| `body_too_large` | 413 | More than 1 MB |
| `wrong_content_type` | 415 | The body must be `application/json` |
| `invalid_input` | 422 | `problems` names the fields |
| `key_reused` | 422 | The retry key belongs to another request |
| `internal` | 500 | A mistake in the platform |
| `temporary` | 503 | Try again after the time in `Retry-After` |
| `unknown_result` | 503 | Send it again with the same retry key to find out |

Codes of a wrong field that the platform finds: `required`, `invalid` and `unknown_field`. A command adds its own.
