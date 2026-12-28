# Quickstart: Settings

You need Docker and Rust 1.94 or newer.

```bash
docker compose up --wait postgres
export DATABASE_URL=postgres://postgres:postgres@127.0.0.1:54320/postgres
```

1. **Settings**: `cargo test -p setting`.
2. **Encryption**: `cargo test -p ecomminux-kernel --lib encryption` and `cargo test -p start-tests --test new_key`.
3. **Speed**: `cargo test -p setting --test settings -- --ignored --nocapture`.
4. **By hand**: `docs/guides/add-a-setting.md`.
