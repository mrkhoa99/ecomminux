# Quickstart: Dry run

You need Docker and Rust 1.94 or newer.

```bash
docker compose up --wait postgres
export DATABASE_URL=postgres://postgres:postgres@127.0.0.1:54320/postgres
```

1. **Commands**: `cargo test -p ecomminux-kernel --test dry_run`
2. **Over HTTP**: `cargo test -p ecomminux-http --test dry_run`
3. **By hand**: `docs/guides/try-a-change.md`
