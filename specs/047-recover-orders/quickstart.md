# Quickstart: Recover stuck orders

You need Docker and Rust 1.94 or newer.

```bash
docker compose up --wait postgres
export DATABASE_URL=postgres://postgres:postgres@127.0.0.1:54320/postgres
```

1. **The rules**: `cargo test -p order --test recover`.
2. **Crashes**: `cargo test -p ecomminux --test crash`. Expected: 300 orders, and at least 20 programs killed.
3. **By hand**: follow `docs/guides/recover-orders.md`.
