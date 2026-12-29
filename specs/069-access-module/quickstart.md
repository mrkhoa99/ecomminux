# Quickstart: Access as a module

You need Docker and Rust 1.94 or newer.

```bash
docker compose up --wait postgres
export DATABASE_URL=postgres://postgres:postgres@127.0.0.1:54320/postgres
```

1. **Rules, keys and the move**: `cargo test -p access`
2. **None, two, failing and silent gatekeepers**: `cargo test -p ecomminux-kernel --test gatekeeper`
3. **The command line**: `cargo test -p start-tests --test start`
