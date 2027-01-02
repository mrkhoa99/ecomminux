# Add an endpoint

An endpoint lets apps, agents and visitors use a command or a read over HTTP. The platform checks the caller, the
retry key and the input, so you write only what is special. This guide continues with `RenamePerson` from
[Write a command](write-a-command.md).

**1. Let the platform read the input.** In `examples/hello/src/people.rs`, add this line above `pub struct RenamePerson`:

```rust
#[derive(Serialize, Deserialize, JsonSchema)]
```

`JsonSchema` is from the library `schemars`. With it, the [description of the API](use-the-api.md) has your endpoint too, and the client for TypeScript knows it.

**2. Add the endpoint** to the list in `endpoints`:

```rust
Endpoint::command::<RenamePerson>(Method::Patch, "/people/{id}", "Changes the name of a person"),
```

The sentence says what somebody gets. It is in the [description of the API](use-the-api.md), and agents and developers choose the right request by it. So do not write how it works, and leave out the full stop.

The address is `/v1/admin/people/people/{id}`: the version, the module, and your text. `{id}` fills the field `id`, and the
body has the other fields. The permission comes from the command. Because there is one, the platform adds `/admin`. A public
endpoint is at `/v1/people/...`.

**3. Test it.** Add this inside `mod tests`:

```rust
    #[sqlx::test]
    async fn a_visitor_cannot_rename_a_person(db: PgPool) {
        let database = database(&db).await;
        let rename = Request::patch("/v1/admin/people/people/1").body(Body::empty());
        let (status, body) = send(&database, rename.unwrap()).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert!(body.contains("not_allowed"));
    }
```

**4. Run the tests:**

```bash
docker compose up --wait postgres
export DATABASE_URL=postgres://postgres:postgres@127.0.0.1:54320/postgres
cargo test -p hello
```

The test `a_person_is_added_and_listed_over_http` shows a complete request with an access key.

## Read data

`list_people` in the same file is a list. Use `Endpoint::read` for one record:

```rust
Endpoint::read("/people/{id}", "Shows a person", Access::Needs(&VIEW), one_person),
```

- The function gets a `Read` with `database`, `caller` and `input`. Use `read.database.read()` for the query.
- The platform has checked the permission. "Is this order yours?" is still your check, with `read.caller`.
- Write `Access::Public` only for data that everybody may see. For the modules of the platform, a test compares all public
  requests with `tests/start/public_requests.txt`. Add yours there.
- If many people ask for the same public data, let the platform [keep the answer](keep-answers.md).

## Lists

A list also gets a `PageRequest`:

- `page.after::<i64>()?` is the place where the page before ended, or `None`.
- Read `page.one_more()` records, and give them to `Page::new` with a function that returns the place of a record.
- The order must never change for a record. The ID is a good one.

The input cannot have fields with the names `limit` and `after`.

## Names that everybody knows

Who knows one list can guess the others, also an AI agent. So use these names for the fields of a read. For the modules of the platform, a test refuses others.

| Name | For |
|---|---|
| `find` | A text that somebody looks for, such as a name or a number |
| `from`, `until` | Days, such as `2026-12-31`. The last one counts too. Add `#[schemars(extend("format" = "date"))]` |
| `from_time`, `until_time` | Exact times |
| `at` | One moment |
| `state` | How far something is |
| `by` | What to group by |
| `sort` | The order |
| `limit`, `after` | Pages. Lists have them already |

- The comment of a field explains it in the description, so write one: `/// The ID of a market. Only its channels.` An ID inside an address, such as `{id}`, is explained by itself.
- A field with fixed words is an enum. For a number, say the limits: `#[schemars(range(min = 1, max = 100))]`. The command or read still checks them.
- **Mark what is about a person** in an answer, such as a name, an email address, a phone number or a street: `#[schemars(extend("x-personal" = true))]`. So a program can take it out before an AI model gets the answer. A field that can have anything, such as a `Value`, needs the mark too, with `false` if nothing in it is about a person.

## Input and output

- A field that may be missing is an `Option`. Do not use `#[serde(default)]`.
- `#[serde(flatten)]`, untagged enums, and enums with data do not work in input. An enum of plain words does.
- `i64` and `u64` are text in JSON, because JavaScript rounds large numbers. Use `u32` for a quantity.
- Use `api::Time` for a time, and `Amount` for money.
- Unknown fields are refused, and the client gets all wrong fields at once, up to 20.

## Ask a company before a change

A transaction must not wait for somebody outside the shop. If a change needs an answer of a company, or a slow look at other modules, give the
endpoint an input that prepares the command:

```rust
impl Prepare for PlaceOrder {
    type Command = SaveOrder;

    async fn prepare(&self, database: &Database, caller: &Caller) -> Result<SaveOrder, CommandError> {
        let totals = checkout::api::totals(database, caller, self.channel).await?;
        Ok(SaveOrder { totals, /* ... */ })
    }
}

Endpoint::prepared::<PlaceOrder>(Method::Post, "/channels/{channel}/orders", "Orders the cart of the caller"),
```

- `prepare` runs without a transaction and has 30 seconds. It can run twice, so it must be safe to repeat.
- The permission is the one of the command. It is checked first.
- A repeat gets the first answer, and is not prepared again.
- Anything can change between `prepare` and the command, so the command must check what matters, under a lock.

## An answer that must not be saved

The answer of a command is saved for a day, so that a repeat gets it again. If it has a secret, use this, with a reason:

```rust
Endpoint::command_without_retry_key::<MakeSecret>(Method::Post, "/secrets", "Makes a secret", "the answer is a secret"),
```

If the client sends such a request twice, it is done twice. `Endpoint::prepared_without_retry_key` does the same for a command that must be prepared.

## Messages of a company

A company that sends something by itself has its own form, and does not know our headers. Use this for it:

```rust
Endpoint::message("/notices/{provider}", "Takes a message of a payment company", take),

async fn take(received: Received<OneProvider>) -> Result<(), CommandError> { /* ... */ }
```

- `received.message` has the headers and the exact bytes. There is no JSON, no retry key and no caller.
- **Everybody can call it.** Check the signature before anything else.
- The company can send the same again, so it must be safe to repeat. Save a [job](work-in-the-background.md), and do the work there.
- The answer is an empty object. An error makes most companies send the message again.

## Change an endpoint

Adding a field to the answer, or an `Option` to the input, is safe. Anything else can break clients. Then keep the old
endpoint and add a new one:

```rust
Endpoint::command::<RenamePerson>(Method::Patch, "/people/{id}", "Changes the name of a person").until(1, "2027-06-01"),
Endpoint::command::<EditPerson>(Method::Patch, "/people/{id}", "Changes the details of a person").since(2),
```

This works when the platform has version 2 of the API. Until then, the start fails with a message. The old endpoint must
stay for at least one more major version of the platform.

What clients see is in the [HTTP contract](../../specs/008-http-api-rules/contracts/http.md).
