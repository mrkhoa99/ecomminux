# Quickstart: Market-specific values

You need Docker and Rust 1.94 or newer.

```bash
docker compose up --wait postgres
export DATABASE_URL=postgres://postgres:postgres@127.0.0.1:54320/postgres
```

1. **Languages and special values**: `cargo test -p catalog --test language --test special`. Expected: all pass, with one test for each edge case and one for all combinations of the six steps.
2. **At the same time**: `cargo test -p catalog --test race`. Expected: no special value breaks a rule, and no change is lost.
3. **Over HTTP**: `cargo test -p catalog --test http`. Expected: an app adds a language and translates a product with two requests.
4. **An older database**: start the version before this one, add a product, then start this one. Expected: the product is the same, and there are no languages.

What clients send is in [contracts/http.md](./contracts/http.md).
