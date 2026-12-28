# Quickstart: Calculation record

You need Docker and Rust 1.94 or newer.

```bash
docker compose up --wait postgres
export DATABASE_URL=postgres://postgres:postgres@127.0.0.1:54320/postgres
```

1. **The rules**: `cargo test -p sales --test calculation --test random`.
2. **Examples of this version**: `cargo test -p checkout --test samples`.
3. **By hand**: follow `docs/guides/explain-an-order.md`.
