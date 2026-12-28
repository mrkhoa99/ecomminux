# Quickstart: Customer groups

You need Docker and Rust 1.94 or newer.

```bash
docker compose up --wait postgres
export DATABASE_URL=postgres://postgres:postgres@127.0.0.1:54320/postgres
```

1. **Groups**: `cargo test -p customer --test groups`
2. **A million customers (SC-002)**: `cargo test -p customer --test groups -- --ignored --nocapture`
3. **By hand**: `docs/guides/customer-groups.md`
