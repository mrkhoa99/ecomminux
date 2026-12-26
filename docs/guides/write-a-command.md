# Write a command

A command is one named change to shop data. It is saved fully or not at all. This guide adds
`people.rename_person` to the sample project in `examples/hello`. You need Rust 1.94 or newer, and Docker.

Look at `AddPerson` in `examples/hello/src/people.rs` first. It is the smallest useful command.

**1. Give each person a version**, so that two people cannot overwrite each other's edits. Create
`examples/hello/migrations/people/0003_person_version.sql`:

```sql
ALTER TABLE person ADD COLUMN version bigint NOT NULL DEFAULT 1;
```

**2. Write the command** in `examples/hello/src/people.rs`, above the tests:

```rust
/// Changes a person's name, and returns the new version.
pub struct RenamePerson {
    pub id: i64,
    /// The version that the caller read.
    pub version: Version,
    pub name: String,
}

impl Command for RenamePerson {
    const NAME: &'static str = "people.rename_person";
    const ACCESS: Access = Access::Needs(&EDIT);
    type Output = Version;

    fn validate(&self, problems: &mut Problems) {
        let valid = !self.name.trim().is_empty();
        problems.check(valid, "name", "required", "Enter a name");
    }

    async fn run(&self, tx: &mut Tx) -> Result<Version, CommandError> {
        // `FOR UPDATE` locks the person until the command ends.
        let current: Option<Version> =
            sqlx::query_scalar("SELECT version FROM people.person WHERE id = $1 FOR UPDATE")
                .bind(self.id)
                .fetch_optional(tx.db())
                .await?;
        let current = current.ok_or(CommandError::NotFound("person"))?;
        let next = self.version.check(current)?;
        sqlx::query("UPDATE people.person SET name = $1, version = $2 WHERE id = $3")
            .bind(&self.name)
            .bind(next)
            .bind(self.id)
            .execute(tx.db())
            .await?;
        tx.record("people.person", self.id, "edited");
        Ok(next)
    }
}
```

Add `Version` to the first line of the file:

```rust
use ecomminux_kernel::command::{Command, CommandError, Problems, Tx, Version};
```

**3. Test it.** Add this inside `mod tests`:

```rust
    #[sqlx::test]
    async fn the_second_of_two_edits_is_refused(db: PgPool) {
        let database = database(&db).await;
        let name = "Anna".to_owned();
        let id = database.execute(&TEST, &AddPerson { name }).await.unwrap();
        let rename = |name: &str| RenamePerson {
            id,
            version: Version::new(1),
            name: name.to_owned(),
        };
        let first = database.execute(&TEST, &rename("Anne")).await;
        assert_eq!(first, Ok(Version::new(2)));
        let second = database.execute(&TEST, &rename("Hanna")).await;
        assert_eq!(second.unwrap_err().kind(), "conflict");
    }
```

**4. Run the tests:**

```bash
docker compose up --wait postgres
export DATABASE_URL=postgres://postgres:postgres@127.0.0.1:54320/postgres
cargo test -p hello
```

Each test gets its own empty database, so your data is safe. To let clients use the command over HTTP, see
[Add an endpoint](add-an-endpoint.md).

## Problems that need the database

`validate` runs before the database is used. If a rule needs data, such as "this SKU is taken", collect the problems in
`run` and end with `problems.into_result()?`. If you want all problems in one answer, check everything there, as
`CreateProduct` in `modules/catalog` does.

## Say who may run it

`ACCESS` names the permission that the caller needs. `EDIT` is declared at the top of the file. A command without
`ACCESS` does not compile. In the tests, the caller `TEST` is the platform itself, which may do everything. See
[Control access](control-access.md).

## Say what changed

Every command must call one of these, or it fails:

```rust
tx.record("people.person", id, "edited"); // kind, record ID, action
tx.nothing_to_record();                   // readers do not need to know
```

The entry is saved together with the change. Search, cache and other readers then find out about it, see
[Follow changes](follow-changes.md).

- Shop owners read these words in the [audit record](read-the-audit-record.md), so choose clear ones. The platform
  adds who ran the command and the result.
- Record the main record, not its parts: the product, not its price row.
- If you edit only a part, lock the main record first with `FOR UPDATE`. Without that lock, readers can
  receive two changes in the wrong order.
- The platform notices a forgotten call. It cannot notice that you recorded the wrong record.

## Use another command

```rust
tx.run(&AddPerson { name }).await?;
```

The other command joins the same transaction, also when it belongs to another module. If it fails, the
whole change fails, even if you ignore its error.

## Safe to send twice

A caller that loses the answer does not know what happened. With a retry key, it can send the same request
again. The work is done once, and a repeat gets the first answer:

```rust
let key = RetryKey::new("7f3c-91aa")?; // a new text for each action
let answer = database.execute_once(&caller, &key, &AddPerson { name }).await?;
answer.output;   // the ID from the first time
answer.repeated; // true if an earlier copy did the work
```

For this, the command needs `#[derive(Serialize)]`, and its output needs `Serialize` and `Deserialize`.

- The answer is saved for 24 hours. Never put a password or a secret token in it.
- Each caller has its own keys, so two callers can choose the same text.
- A key used for another request gives the error `KeyReused`.
- When you add a field to a command later, make it an `Option` with
  `#[serde(skip_serializing_if = "Option::is_none")]`. If not, a request from before your update is refused
  when it is sent again.
- Do not use a `HashSet` in the input. Its order changes, so a repeat would look like another request.
- A key protects the shop's database only. A payment provider needs its own key.

## Rules

- Never call a network service, a plugin or an AI model inside `run`. The transaction holds locks.
- Before you rely on a value, lock its row with `FOR UPDATE`, or put the condition in the `UPDATE`.
- Lock the main record first, and read its parts with a second statement. One statement that does both can give a new
  version with old parts.
- When you change several rows, lock them in the same order every time, such as by ID.
- `run` can be repeated after a conflict, so do not keep results outside it.
- Never put personal data in a `Problems` message or in `CommandError::internal`.
- To read data, use `database.read()`. PostgreSQL refuses a change through it.
