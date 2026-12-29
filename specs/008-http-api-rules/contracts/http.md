# Contract: What a Client Sees

The names are final when this spec is done.

## A change

```http
POST /v1/admin/people/people
Authorization: Bearer ecomminux_4f...
Idempotency-Key: 7f3c-91aa
Content-Type: application/json

{"name": "Anna"}
```

```http
HTTP/1.1 200 OK
Request-Id: 0c1f...
Idempotency-Replayed: false
Content-Type: application/json

"12"
```

The body is the output of the command. Every change needs an `Idempotency-Key` with 1 to 255 characters. Use a new
one for each action, and the same one when you send that action again.

## A list

```http
GET /v1/kernel/audit?staff=3&since=2026-12-18T00:00:00Z&limit=50
```

```json
{"items": [{"id": "8123", "command": "catalog.rename_product"}], "next": "5b0e..."}
```

For the next page, send the same request with `after=5b0e...`. On the last page, `next` is `null`. `limit` is 1 to
100, and normally 50.

## An error

```http
HTTP/1.1 422 Unprocessable Entity
Request-Id: 0c1f...
Content-Type: application/problem+json
```

```json
{
  "status": 422,
  "title": "Unprocessable Entity",
  "detail": "the input is not valid",
  "code": "invalid_input",
  "request_id": "0c1f...",
  "problems": [{"field": "name", "code": "required", "message": "Enter a name"}]
}
```

Decide with `code`, not with `detail`: the texts for people can change. All codes are in the
[data model](../data-model.md#errors).

## Who is calling

| Caller | Header |
|---|---|
| App or agent | `Authorization: Bearer <access key>` |
| Visitor | `Visitor: <text>`. Get one with `POST /v1/kernel/visitors`, and keep it like a password |
| Neither | A new visitor for this request. Enough to read what is public |

The platform never reads an access key from the address.

## Limits

| Limit | Value |
|---|---|
| Size of a body | 1 MB |
| Time for a body to arrive | 10 seconds |
| Wrong fields in one error | 20 |
| Time for a read | 30 seconds |

## Values

| Kind | Form |
|---|---|
| IDs, versions and other 64-bit numbers | Text, such as `"9007199254740993"` |
| Amounts of money | `{"amount": "12.50", "currency": "EUR"}` |
| Small numbers, such as a quantity | A number |
| Times | Text in UTC, such as `"2026-12-20T14:05:00Z"` |

The input of a change is only in the body. A value after `?` is refused, because addresses are written to many logs.

## Endpoints of the platform

| Endpoint | Purpose | Permission |
|---|---|---|
| `POST /v1/kernel/visitors` | A new text for a visitor. Needs no retry key | Public |
| `GET /v1/kernel/audit` | The audit record, with the filters of `ecomminux audit` | `kernel.read_audit` |
| `GET /v1/kernel/audit/{entry}/changes` | All changed records of one entry | `kernel.read_audit` |

## Promises

1. Every answer has a `Request-Id`, and every error has the form above.
2. A code never changes its meaning. New codes can be added.
3. New fields can appear in an answer, so a client must ignore those that it does not know.
4. Every answer has `Cache-Control: no-store`, because it can depend on the caller.
5. An endpoint keeps working in its version for at least one more major version of the platform after its replacement.
