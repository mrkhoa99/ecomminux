# Quickstart: Safe Retries

You need Docker and Rust 1.94 or newer.

```bash
docker compose up --wait postgres
export DATABASE_URL=postgres://postgres:postgres@127.0.0.1:54320/postgres
```

1. **All retry tests**: `cargo test -p ecomminux-kernel --test retry`. Expected: all pass, including 1,000 requests with random failures and 1,000 groups of 5 copies.
2. **The sample**: `cargo test -p hello`. Expected: `AddPerson` sent twice with one key adds one person.
3. **A killed program**: `cargo test -p start-tests --test command`. Expected: all pass.

The API is in [contracts/safe-retries.md](./contracts/safe-retries.md).
