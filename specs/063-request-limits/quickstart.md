# Quickstart: Request limits

You need Docker and Rust 1.94 or newer.

```bash
docker compose up --wait postgres
export DATABASE_URL=postgres://postgres:postgres@127.0.0.1:54320/postgres
```

1. **The rules**: `cargo test -p ecomminux-http --lib limit`
2. **A greedy sender**: `cargo test -p ecomminux-http --test limits`
3. **The settings**: `cargo test -p start-tests --test start`
4. **By hand**: `docs/guides/open-to-the-internet.md`
