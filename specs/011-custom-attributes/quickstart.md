# Quickstart: Custom attributes

You need Docker and Rust 1.94 or newer.

```bash
docker compose up --wait postgres
export DATABASE_URL=postgres://postgres:postgres@127.0.0.1:54320/postgres
```

1. **Attributes and values**: `cargo test -p catalog --test attribute --test value`. Expected: all pass, with every kind and every limit.
2. **At the same time**: `cargo test -p catalog --test race`. Expected: after 1,000 saves and many changed rules, no value breaks a rule.
3. **Over HTTP**: `cargo test -p catalog --test http`. Expected: an app adds an attribute and sets it with two requests, and a caller without the new permission is refused.
4. **An older database**: start the version before this one, add a product, then start this one. Expected: the product is still there, with empty `attributes`.

What clients send is in [contracts/http.md](./contracts/http.md).
