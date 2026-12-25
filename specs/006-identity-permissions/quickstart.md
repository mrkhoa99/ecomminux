# Quickstart: Identity and Permissions

You need Docker and Rust 1.94 or newer.

```bash
docker compose up --wait postgres
export DATABASE_URL=postgres://postgres:postgres@127.0.0.1:54320/postgres
```

1. **All access tests**: `cargo test -p ecomminux-kernel --test access`. Expected: all pass, including 1,000 rounds of two owners who remove each other.
2. **The sample**: `cargo test -p hello`. Expected: a caller without `people.edit` cannot add a person.
3. **The first owner**: `cargo test -p start-tests`. Expected: `add-owner` works on an empty database.

The API is in [contracts/access.md](./contracts/access.md).
