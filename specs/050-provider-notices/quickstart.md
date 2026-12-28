# Quickstart: Provider notices

You need Docker and Rust 1.94 or newer.

```bash
docker compose up --wait postgres
export DATABASE_URL=postgres://postgres:postgres@127.0.0.1:54320/postgres
```

1. **The endpoint**: `cargo test -p ecomminux-http --test messages`.
2. **Notices**: `cargo test -p payment --test notices --test notices_random`.
3. **By hand**: the part about notices in `docs/guides/take-payments.md`.
