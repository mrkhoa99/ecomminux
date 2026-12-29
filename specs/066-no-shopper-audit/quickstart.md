# Quickstart: No audit entries of shoppers

You need Docker and Rust 1.94 or newer.

```bash
docker compose up --wait postgres
export DATABASE_URL=postgres://postgres:postgres@127.0.0.1:54320/postgres
```

1. **Every caller and result**: `cargo test -p ecomminux-kernel --test audit every_caller`
2. **A signed-in customer**: `cargo test -p ecomminux-kernel --test session`
3. **A cart over HTTP**: `cargo test -p customer --test accounts`
