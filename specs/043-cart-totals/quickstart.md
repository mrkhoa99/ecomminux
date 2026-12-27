# Quickstart: Cart totals

You need Docker and Rust 1.94 or newer.

```bash
docker compose up --wait postgres
export DATABASE_URL=postgres://postgres:postgres@127.0.0.1:54320/postgres
```

1. **The rules**: `cargo test -p checkout`. Expected: all pass, with 10,000 random carts.
2. **The speed**: `cargo test --release -p checkout --test speed -- --ignored --nocapture`. Expected: less than 100 ms.
3. **By hand**: follow `docs/guides/show-totals.md`.
