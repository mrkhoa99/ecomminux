# Quickstart: Capture and refund

You need Docker and Rust 1.94 or newer.

```bash
docker compose up --wait postgres
export DATABASE_URL=postgres://postgres:postgres@127.0.0.1:54320/postgres
```

1. **Refunds and captures**: `cargo test -p payment --test moves --test moves_random`.
2. **By hand**: `docs/guides/refund-a-payment.md`.
