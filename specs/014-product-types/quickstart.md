# Quickstart: Product types

You need Docker and Rust 1.94 or newer.

```bash
docker compose up --wait postgres
export DATABASE_URL=postgres://postgres:postgres@127.0.0.1:54320/postgres
```

1. **Types and their products**: `cargo test -p catalog --test product_type`. Expected: all pass, with one test for each edge case.
2. **At the same time**: `cargo test -p catalog --test race`. Expected: no product has a value that its type does not have.
3. **Over HTTP**: `cargo test -p catalog --test http`. Expected: an app makes a type and a product with two requests, and a caller without the permission is refused.
4. **An older database**: start the version before this one, add a product, then start this one. Expected: the product is still there, without a type.

What clients send is in [contracts/http.md](./contracts/http.md).
