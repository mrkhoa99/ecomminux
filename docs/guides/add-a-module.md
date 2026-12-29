# Add a module

A module is a named part of the platform with its own tables. This guide adds one to the sample project
in `examples/hello`. You need Rust 1.94 or newer, and Docker.

**1. Write the storage change** in `examples/hello/migrations/visits/0001_visit.sql`:

```sql
CREATE TABLE visit (
    id   bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    page text NOT NULL
);
```

**2. Write the module** in `examples/hello/src/main.rs`:

```rust
struct Visits;

impl Module for Visits {
    fn name(&self) -> &'static str {
        "visits"
    }
    fn migrations(&self) -> Option<Migrator> {
        Some(sqlx::migrate!("migrations/visits"))
    }
}
```

**3. Add it to the list** in `main`:

```rust
ecomminux_cli::run(vec![Box::new(Greeting), Box::new(People), Box::new(ShortNames), Box::new(Visits)])
```

**4. Run it:**

```bash
docker compose up --wait postgres
export DATABASE_URL=postgres://postgres:postgres@127.0.0.1:54320/postgres
mkdir -p /tmp/hello-files && export ECOMMINUX_FILES=/tmp/hello-files
cargo run -p hello -- run
```

**5. Check it** in a second terminal. `visits` has the state `ready`:

```bash
curl -s 127.0.0.1:4001/status
```

The table is `visits.visit`. Each module has its own PostgreSQL schema.

## Rules

- If your module needs another one, name it in `needs()`. It is then set up first. Otherwise the order of
  the list counts, also for [hooks](add-a-hook.md).
- List the module's permissions in `permissions()`, see [Control access](control-access.md).
- For values that staff can change, see [Add a setting](add-a-setting.md).
- To add a rule to another module, use a [hook](add-a-hook.md).
- To use your own list of staff and apps, use `gatekeeper()`, see [Control access](control-access.md#without-the-module).
- For a command that operators type, such as `audit`, use `operator_commands()`. `modules/audit/src/operator.rs` is an example.
- Never edit a storage change after a release. Add `0002_...sql` instead.
- Do not write `BEGIN`, `COMMIT` or `-- no-transaction` in a storage change.
- Do not read or change another module's tables.
- In your own project, copy `examples/hello/build.rs` too. Without it, Cargo does not notice new `.sql` files.
