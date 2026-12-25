# Quickstart: Hooks

You need Docker and Rust 1.94 or newer.

```bash
docker compose up --wait postgres
export DATABASE_URL=postgres://postgres:postgres@127.0.0.1:54320/postgres
```

1. **The rules**: `cargo test -p ecomminux-kernel --test hook`. Expected: all pass, with every order of four modules and 1,000 commands with random refusals.
2. **The sample**: `cargo test -p hello`. Expected: the sample module refuses a person, and nothing is saved.
3. **The list**: `cargo run -p hello -- hooks`. Expected: the place of the module `people`, with its hook. It works without `DATABASE_URL` too.

The names are in [contracts/hooks.md](./contracts/hooks.md).
