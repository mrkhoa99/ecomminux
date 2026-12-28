# Quickstart: Finish an order

You need Docker and Rust 1.94 or newer.

```bash
docker compose up --wait postgres
export DATABASE_URL=postgres://postgres:postgres@127.0.0.1:54320/postgres
```

1. **The rules**: `cargo test -p sales`. Expected: all pass, with 1,000 random orders that are finished.
2. **The speed**: `cargo test --release -p sales --test speed -- --ignored --nocapture`. Expected: less than 50 ms.
3. **By hand**: follow `docs/guides/place-an-order.md`.
