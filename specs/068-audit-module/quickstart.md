# Quickstart: Audit as a module

You need Docker and Rust 1.94 or newer.

```bash
docker compose up --wait postgres
export DATABASE_URL=postgres://postgres:postgres@127.0.0.1:54320/postgres
```

1. **Entries, search and the move**: `cargo test -p audit`
2. **Another recorder, two and none**: `cargo test -p ecomminux-kernel --test recorder`
3. **Kills, and the command line**: `cargo test -p start-tests audit`
