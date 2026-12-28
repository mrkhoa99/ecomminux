# Quickstart: Customer accounts

You need Docker and Rust 1.94 or newer.

```bash
docker compose up --wait postgres
export DATABASE_URL=postgres://postgres:postgres@127.0.0.1:54320/postgres
```

1. **Accounts**: `cargo test -p customer`.
2. **Sessions**: `cargo test -p ecomminux-kernel --test session`.
3. **By hand**: `docs/guides/sign-in-customers.md`.
