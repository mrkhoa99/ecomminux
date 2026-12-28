# Quickstart: Customer group prices

You need Docker and Rust 1.94 or newer.

```bash
docker compose up --wait postgres
export DATABASE_URL=postgres://postgres:postgres@127.0.0.1:54320/postgres
```

1. **Prices**: `cargo test -p pricing --test groups`
2. **Cart and total**: `cargo test -p checkout --test groups`
3. **Random changes (SC-001)**: `cargo test -p pricing --test random_lists -- --nocapture`
4. **Speed (SC-002)**: `cargo test -p pricing --test speed many_lists -- --ignored --nocapture`
