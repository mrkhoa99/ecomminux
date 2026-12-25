# Research: HTTP API Rules

Checked on 2026-12-25 with a throwaway Rust program and the source of axum 0.8.9.

## 1. How a module offers an endpoint

- **Decision**: `Module::endpoints` returns a list of `Endpoint` values. `Endpoint::command::<RenameProduct>(...)` takes the name, permission and input from the command.
- `kernel` stays free of HTTP code. The tools for agents (later) and the API description (F21) can read the same list.
- **Not chosen**: each module gives an axum router. It is flexible, but a module could then answer in its own way, and nobody could check the list at the start.

## 2. Reporting every wrong field

serde stops at the first wrong field. The spec asks for all of them.

- **Decision**: our own reader for input, on top of serde. It knows the fields of each struct, so it finds unknown ones, gives `required` for missing ones, and reads the input again until it finds no new mistake.
- **Tested** with an order that had 9 mistakes: unknown, missing and wrong fields, also inside a list. All 9 were reported in one answer.
- **Tested**: a normal order takes 0.02 ms, in a debug build.
- At most 20 mistakes are reported, and the search stops after 50 ms. Otherwise a large wrong body would cost much time.
- **Limits**, written in the guide: a field that may be missing must be an `Option`, not `#[serde(default)]`. `#[serde(flatten)]`, untagged enums and enums with data are not supported in input.

## 3. IDs and amounts as text

JavaScript rounds whole numbers above 9,007,199,254,740,991.

- **Decision**: the platform writes every 64-bit number as text, and accepts it only as text. Smaller numbers, such as a quantity, stay numbers. The type decides, so nobody can forget it.
- **Tested**: the ID 9007199254740993 keeps its value in both directions, also inside another type and in a list.
- Amounts of money are already text since F2: `{"amount": "12.50", "currency": "EUR"}`.
- **Not chosen**: an attribute on each ID. One forgotten attribute would be noticed only with very large IDs.

## 4. Errors

- **Decision**: the standard form for errors, RFC 9457 (`application/problem+json`), with our own `code`, `problems` and `request_id`.
- The code comes from `CommandError::kind`, so HTTP, the log and the audit record use the same words.

## 5. Retry keys

- **Decision**: the header `Idempotency-Key`, which other platforms use and a draft standard describes. The answer has `Idempotency-Replayed: true` or `false`.
- `unknown_result` and `temporary` give 503 with `Retry-After`. With the same retry key, trying again is always safe.
- An endpoint that cannot save its answer uses `Endpoint::command_without_retry_key` and gives a reason. It refuses a retry key, so that no client trusts it.

## 6. Callers

- **Decision**: `Authorization: Bearer <access key>`, the standard header.
- **Visitors**: the platform makes 32 random bytes as text. The client sends it in the header `Visitor`. Only a fingerprint (SHA-256) becomes the ID of the visitor, so neither the database nor the log has the text.
- A visitor's change without this text is refused. Otherwise a repeat would look like a new visitor, and the change would be made twice.
- The platform saves nothing when it makes a text, so nobody can fill the storage with visitors. It also cannot know whether a text was really made by it. A client that chooses a weak one harms only itself.

## 7. Versions

- **Decision**: one number at the start of the address, such as `/v1/catalog/products`. All of the API has the same number.
- An endpoint that did not change is also available in the next version, without more code. A client can therefore move to `/v2` completely.
- An old version that will end sends the standard headers `Deprecation` (RFC 9745) and `Link` with the address of the new one.
- Adding a field to an answer does not break clients. Removing or renaming one does.

## 8. Pages

- **Decision**: `?limit=50&after=...`. The answer has `items` and `next`, which is empty on the last page.
- `next` contains the last record and a fingerprint of the endpoint and its filters. With another list or other filters, it is an input error.
- It is not a secret. A client that changes it can only start at another place in a list that it may read anyway.

## 9. Size and time

- **Decision**: a body may have 1 MB and must arrive within 10 seconds.
- axum has no time limit for the first lines of a request, before our code runs. Such a connection uses little memory and delays nobody. The operator's server in front must have a limit, and F20 looks at this again.
- **Changed while building**: reads waited 30 seconds for a connection when the database was away, the default of sqlx. Now it is 5 seconds, and a read is stopped in PostgreSQL after 30 seconds.

## 10. Finding a request in the log

- **Decision**: 16 random bytes as text, in the header `Request-Id` of every answer and in every line that the request writes to the log.
- The entry of a failed command (F7) is written by its own task. That task must keep the ID too.

## 11. Results

- **SC-002**: 1,000 changes from 20 clients, while two programs were killed again and again and clients left early. Each change had one effect, and every client got the right ID.
- **SC-004**: the middle time of a command with a retry key was 4.06 ms direct and 4.16 ms over HTTP, with 3,000 of each, a release build and PostgreSQL 18 in Docker. HTTP adds about 0.1 ms.
- **SC-006**: the guide, followed step by step in a copy, needs 2 lines of code for an endpoint.
