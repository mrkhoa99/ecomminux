# Contract: Module

This is what a module author writes. The names are final when this spec is done.

```rust
use ecomminux_kernel::{Module, Migrator};

pub struct Greeting;

impl Module for Greeting {
    fn name(&self) -> &'static str { "greeting" }
    fn needs(&self) -> &'static [&'static str] { &["people"] }        // default: none
    fn migrations(&self) -> Option<Migrator> { Some(sqlx::migrate!()) } // default: none
}
```

A project's `main.rs`:

```rust
fn main() -> std::process::ExitCode {
    ecomminux_cli::run(vec![Box::new(People), Box::new(Greeting)])
}
```

## Promises to the module author

1. Your changes run after those of every module you need.
2. Each change runs once, even when several copies start together.
3. A change that fails leaves nothing behind.
4. Table names without a schema go to your module's schema.

## Rules for the module author

1. Put changes in `migrations/`, named `0001_description.sql`, `0002_...`.
2. Never edit a change after a release. Add a new one.
3. Do not write `BEGIN`, `COMMIT` or `-- no-transaction` in a change.
4. Add a `build.rs` with `cargo:rerun-if-changed=migrations`, or Cargo does not notice new files.
5. Do not create or change anything in another module's schema.

Later specs add commands, routes and jobs to this trait. Each will have a default, so existing modules
keep compiling.
