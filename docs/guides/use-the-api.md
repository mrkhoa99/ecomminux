# Use the API from a program

A shop can describe its own API, with all modules that it has. So a program, a tool or an AI agent can read which requests exist, and a client library is made from it.

## Get the description

```bash
cargo run --bin ecomminux -- api > api.json            # everything
cargo run --bin ecomminux -- api --public > api.json   # only what a storefront can use
```

It is [OpenAPI 3.1](https://spec.openapis.org/oas/v3.1.0), which most tools can read. It needs no database.

A running shop gives the public part to everybody, at `GET /v1/kernel/description`. The rest is not there, because nobody on the internet needs to know what staff can do.

| Word | Meaning |
|---|---|
| `summary` | What the request does, in one sentence |
| `x-permission` | What the key needs, such as `sales.view` |
| `x-dry-run` | You can [ask what would happen](try-a-change.md) |
| `x-personal` | A field of an answer that is about a person, such as a name or a street. Take it out before you give the answer to an AI model |
| `x-line` | The form of one line in a [file with lines](load-products.md) |

**Every 64-bit number, such as an ID, is text,** because JavaScript rounds large numbers.

## Use the client for TypeScript

It is in [`clients/typescript`](../../clients/typescript). Make it again after you add a module or change an endpoint, because each shop has its own requests:

```bash
cargo run --bin ecomminux -- api > clients/typescript/api.json
cd clients/typescript && npm ci --ignore-scripts && npm run build
```

```ts
import { connect } from "@ecomminux/client";

const shop = connect({ address: "https://shop.example.com", key: () => session });

const { data, error } = await shop.GET("/v1/admin/catalog/products", { params: { query: { limit: 20 } } });
if (error) console.log(error.code, error.detail);
else for (const product of data.items) console.log(product.name);
```

The editor knows all addresses, fields and answers, and a missing or wrong field is an error before the program runs.

- **A refused request does not throw.** It gives `error`, with a `code` for the program and the wrong fields in `problems`. Only a network error throws.
- **Each change gets an `Idempotency-Key` by itself.** After a network error you do not know if the change was done. To send it again safely, choose the key yourself and give the same one both times: `headers: { "Idempotency-Key": key }`.
- **For a buyer who is not signed in,** call `POST /v1/kernel/visitors` once, keep the text, and give it as `visitor`.
- **For a list,** send the `next` of the answer as `after`, until it is `null`.
- **A file** is a `Blob`. Lines are one text, and the answer needs `parseAs: "text"`.
- An unknown field is found only by the server, with the code `unknown_field`.

For another language, give `api.json` to a generator such as [OpenAPI Generator](https://openapi-generator.tech). It does not know that a change needs a new `Idempotency-Key`, so send one yourself.

## In a module

The description comes from the types of your endpoint. Add `JsonSchema` to them, otherwise the program does not compile:

```rust
use schemars::JsonSchema;

/// Gives a wish list a new name.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct RenameList {
    pub list: i64,
    /// Up to 100 characters.
    pub name: String,
}
```

- **Comments with `///` are in the description.** Write them for somebody who uses the API. For a note to developers, use `//`.
- If a field writes itself in another way (`serialize_with`), say how: `#[schemars(with = "String")]`.
- If two types of one module have the same name, give one of them another: `#[schemars(rename = "PaymentState")]`. A test finds it.
- **It cannot be wrong for long.** In a development build, each request and each answer is compared with the description. If they differ, the answer is 500, and the log says which field.
