# Quickstart: Downloadable products

You need Docker and Rust 1.94 or newer.

```bash
docker compose up --wait postgres
export DATABASE_URL=postgres://postgres:postgres@127.0.0.1:54320/postgres
```

1. **Downloads**: `cargo test -p download`.
2. **Speed**: `cargo test --release -p download --test speed -- --ignored --nocapture`.
3. **By hand**: `docs/guides/sell-downloads.md`.
