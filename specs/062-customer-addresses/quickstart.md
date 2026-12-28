# Quickstart: Customer addresses

You need Docker and Rust 1.94 or newer.

```bash
docker compose up --wait postgres
export DATABASE_URL=postgres://postgres:postgres@127.0.0.1:54320/postgres
```

1. **Addresses**: `cargo test -p customer --test addresses`
2. **An order with one**: `cargo test -p sales --test saved_address`
3. **By hand**: `docs/guides/sign-in-customers.md`
