# Quickstart: Markets and channels

You need Docker and Rust 1.94 or newer.

```bash
docker compose up --wait postgres
export DATABASE_URL=postgres://postgres:postgres@127.0.0.1:54320/postgres
```

1. **Markets, channels and offers**: `cargo test -p catalog --test market --test offer`. Expected: all pass, with one test for each edge case.
2. **At the same time**: `cargo test -p catalog --test race`. Expected: no country is in two markets, and no setting is lost.
3. **Over HTTP**: `cargo test -p catalog --test http`. Expected: an app opens a market with four requests, and a caller without the new permission is refused.
4. **An older database**: start the version before this one, add a product, then start this one. Expected: the product is still there, and there are no markets.

What clients send is in [contracts/http.md](./contracts/http.md).
