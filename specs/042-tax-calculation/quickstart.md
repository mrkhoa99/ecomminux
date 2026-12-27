# Quickstart: Tax calculation

You need Docker and Rust 1.94 or newer.

```bash
docker compose up --wait postgres
export DATABASE_URL=postgres://postgres:postgres@127.0.0.1:54320/postgres
```

1. **The rules**: `cargo test -p tax`. Expected: all pass, with 10,000 random orders.
2. **The speed**: `cargo test --release -p tax --test speed -- --ignored --nocapture`. Expected: less than 50 ms.
3. **By hand**: follow `docs/guides/charge-tax.md`.
