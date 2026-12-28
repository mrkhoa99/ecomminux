# Quickstart: Guest cart after sign-in

You need Docker and Rust 1.94 or newer.

```bash
docker compose up --wait postgres
export DATABASE_URL=postgres://postgres:postgres@127.0.0.1:54320/postgres
```

1. **Carts**: `cargo test -p cart --test join`
2. **Choices**: `cargo test -p checkout --test join`
3. **By hand**: fill a cart as in `docs/guides/build-a-cart.md`, and then sign in with the same header `Visitor`.
