# Quickstart: Products and variants

You need Docker and Rust 1.94 or newer.

```bash
docker compose up --wait postgres
export DATABASE_URL=postgres://postgres:postgres@127.0.0.1:54320/postgres
```

1. **The rules**: `cargo test -p catalog`. Expected: all pass, with 1,000 products that want 100 SKUs, and 1,000 edits by 10 callers.
2. **The layers**: `cargo test -p start-tests --test layers`. Expected: no framework crate uses a module.
3. **The places**: `cargo run --bin ecomminux -- hooks`. Expected: `catalog.before_save_product` and `catalog.delivery_kinds`, without hooks. It needs no database.
4. **The program**: `cargo run --bin ecomminux -- run`. Expected: the module `catalog` is ready, and `GET /v1/admin/catalog/products` answers 401 without a key.

What clients send is in [contracts/http.md](./contracts/http.md).
