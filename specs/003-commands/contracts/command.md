# Contract: Command

The names are final when this spec is done.

## Writing a command

```rust
pub struct RenameProduct {
    pub id: i64,
    pub version: Version,
    pub name: String,
}

impl Command for RenameProduct {
    const NAME: &'static str = "catalog.rename_product";
    const ACCESS: Access = Access::Needs(&EDIT); // since spec F6
    type Output = Version;

    fn validate(&self, problems: &mut Problems) {
        problems.check(!self.name.trim().is_empty(), "name", "required", "Enter a name");
    }

    async fn run(&self, tx: &mut Tx) -> Result<Version, CommandError> {
        let current: Option<Version> =
            sqlx::query_scalar("SELECT version FROM catalog.product WHERE id = $1 FOR UPDATE")
                .bind(self.id)
                .fetch_optional(tx.db())
                .await?;
        let current = current.ok_or(CommandError::NotFound("product"))?;
        let next = self.version.check(current)?; // Conflict if someone else saved first
        sqlx::query("UPDATE catalog.product SET name = $1, version = $2 WHERE id = $3")
            .bind(&self.name)
            .bind(next)
            .bind(self.id)
            .execute(tx.db())
            .await?;
        tx.record("catalog.product", self.id, "edited"); // since spec F4
        Ok(next)
    }
}
```

`LIMIT` can also be set. The default is 5 seconds.

## Running a command

```rust
let version = database.execute(&caller, &RenameProduct { id, version, name }).await?;
```

Inside another command, also one from a different module:

```rust
tx.run(&stock::ReserveStock { variant, quantity }).await?;
```

## Reading

```rust
let count: i64 = sqlx::query_scalar("SELECT count(*) FROM catalog.product")
    .fetch_one(database.read())
    .await?;
```

A write through `read()` is refused by PostgreSQL.

## Promises

1. `Ok` means that everything was saved. An error other than `UnknownResult` means that nothing was saved.
2. `validate` of a nested command runs too, before that command changes anything.
3. If a nested command fails, the whole command fails, even if the outer command ignores the error.
4. A command may run again after a conflict. Each time, it starts with a new transaction.
5. If the caller stops waiting, the change is still saved fully or not at all.

## Rules for the author

1. Do not call a network service, a plugin or an AI model in `run`.
2. Do not keep results between attempts, for example in a global value.
3. Before you rely on a value, lock the row with `FOR UPDATE`, or put the condition in the `UPDATE`.
4. When you change several rows, always lock them in the same order, such as by ID.
5. Do not put personal data in a command's name or in the messages of `Problems`.
