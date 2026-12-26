# Quickstart: Translated labels

You need Docker and Rust 1.94 or newer.

```bash
docker compose up --wait postgres
export DATABASE_URL=postgres://postgres:postgres@127.0.0.1:54320/postgres
```

1. **Labels and words**: `cargo test -p catalog --test label`. Expected: all pass, with one test for each edge case.
2. **At the same time**: `cargo test -p catalog --test race`. Expected: no translation belongs to something that is gone, and no change is lost.
3. **Over HTTP**: `cargo test -p catalog --test http`. Expected: an app reads the missing labels, translates them, and the list is empty.
4. **An older database**: start the version before this one, add a product with options, then start this one. Expected: the product is the same, and its options are in the list of missing labels after a language is added.

What clients send is in [contracts/http.md](./contracts/http.md).
