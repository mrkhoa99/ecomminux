# Quickstart: Pay later

You need Docker and Rust 1.94 or newer.

```bash
docker compose up --wait postgres
export DATABASE_URL=postgres://postgres:postgres@127.0.0.1:54320/postgres
```

1. **The rules of payments**: `cargo test -p payment --test later`.
2. **Orders**: `cargo test -p sales --test pay_later`.
3. **By hand**: follow `docs/guides/pay-later.md`.
