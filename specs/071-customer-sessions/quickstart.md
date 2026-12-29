# Quickstart: Sessions in the module `customer`

You need Docker and Rust 1.94 or newer.

```bash
docker compose up --wait postgres
export DATABASE_URL=postgres://postgres:postgres@127.0.0.1:54320/postgres
```

1. **None, two, failing and silent modules**: `cargo test -p ecomminux-kernel --test session`
2. **Signing in, and the update**: `cargo test -p customer`
3. **Two million sessions** (SC-003): `cargo test --release -p customer --test speed -- --ignored --nocapture`
