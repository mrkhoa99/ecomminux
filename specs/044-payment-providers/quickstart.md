# Quickstart: Payment providers

You need Docker and Rust 1.94 or newer.

```bash
docker compose up --wait postgres
export DATABASE_URL=postgres://postgres:postgres@127.0.0.1:54320/postgres
```

1. **The rules**: `cargo test -p payment`. Expected: all pass, with 1,000 random payments.
2. **The speed**: `cargo test --release -p payment --test speed -- --ignored --nocapture`. Expected: less than 25 ms.
3. **By hand**: follow `docs/guides/take-payments.md`.
