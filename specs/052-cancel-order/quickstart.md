# Quickstart: Cancel an order

You need Docker and Rust 1.94 or newer.

```bash
docker compose up --wait postgres
export DATABASE_URL=postgres://postgres:postgres@127.0.0.1:54320/postgres
```

1. **The money**: `cargo test -p payment --test cancel`.
2. **The orders**: `cargo test -p sales --test cancel --test cancel_random`.
3. **By hand**: `docs/guides/cancel-an-order.md`.
