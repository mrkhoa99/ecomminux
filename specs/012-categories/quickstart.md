# Quickstart: Categories

You need Docker and Rust 1.94 or newer.

```bash
docker compose up --wait postgres
export DATABASE_URL=postgres://postgres:postgres@127.0.0.1:54320/postgres
```

1. **The tree and its products**: `cargo test -p catalog --test category --test placement`. Expected: all pass, with one test for each edge case.
2. **At the same time**: `cargo test -p catalog --test race`. Expected: after 1,000 random moves, the tree has no loop and no category is lost.
3. **Over HTTP**: `cargo test -p catalog --test http`. Expected: an app builds a small tree and sorts products, and a caller without the new permission is refused.
4. **An older database**: start the version before this one, add a product, then start this one. Expected: the product is still there, in no category.

What clients send is in [contracts/http.md](./contracts/http.md).
