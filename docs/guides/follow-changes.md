# Follow changes

A follower gets every change and does its own work, such as updating search or clearing a cache. It never
misses a saved change. For a copy that must be built again while people read it, [keep an index](keep-an-index.md). This guide shows one that keeps a list of people's names in lowercase, for searching.

## The work

The work is a normal command. It loads the current data, because an entry says only *what* changed:

```rust
struct UpdateNames {
    ids: Vec<i64>,
}

impl Command for UpdateNames {
    const NAME: &'static str = "search.update_names";
    const ACCESS: Access = Access::Needs(&UPDATE); // a permission that the module declares
    type Output = ();

    async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
        sqlx::query(
            "INSERT INTO search.name (id, name) SELECT id, lower(name) FROM people.person WHERE id = ANY ($1)
             ON CONFLICT (id) DO UPDATE SET name = excluded.name",
        )
        .bind(&self.ids)
        .execute(tx.db())
        .await?;
        tx.nothing_to_record(); // a copy of data that is already in the log
        Ok(())
    }
}
```

The example reads `people.person` directly to stay short. A real module asks the `people` module through its
`api.rs`.

## The follower

It says which changes it needs, which command it runs for them, and how to build everything from the existing data:

```rust
struct FollowPeople;

impl Follow for FollowPeople {
    const NAME: &'static str = "search.people";
    const KINDS: &'static [&'static str] = &["people.person"];
    type Update = UpdateNames;

    fn update(changes: &[Change]) -> UpdateNames {
        UpdateNames { ids: changes.iter().map(|change| change.record_id).collect() }
    }

    async fn build(database: &Database) -> Result<(), CommandError> {
        let ids = sqlx::query_scalar("SELECT id FROM people.person")
            .fetch_all(database.read())
            .await?;
        database.execute(&Caller::system("search"), &UpdateNames { ids }).await
    }
}
```

List it in the module:

```rust
fn followers(&self) -> Vec<Follower> {
    vec![Follower::of::<FollowPeople>()]
}
```

Every copy of the program with the role `worker` or `all` can run it, but only one does at a time. If that one stops,
another one goes on. `build` runs at the first start, because the shop may already have data. A large shop builds in smaller
parts. If `update` fails, it is tried again until it succeeds, because passing over a change would make the result wrong.

## Work outside the database

The update is saved together with the place in the change log, so it counts exactly once. A web request cannot be part of
that. Let the update add a [job](work-in-the-background.md) for it.

## Rules

- Load the current data. The record may have changed again, or be gone.
- Never do network work inside the update.
- When you no longer use a follower, call `database.remove_reader(name)`.
- Entries are kept for 7 days, and then [removed at night](run-at-a-fixed-time.md#what-the-platform-removes-every-night). A follower that stopped for longer builds everything again.
- Followers need a direct connection to PostgreSQL, not PgBouncer in transaction mode.
- A major upgrade of PostgreSQL gives the server a new identity, so all followers build again after it.

To see how far behind each follower is, look at `readers` in `/status` on the operator address.
