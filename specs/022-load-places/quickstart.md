# Quickstart: Load more than products

```bash
cargo test -p catalog --test load_places
cargo test -p catalog --test race loads
cargo test --release -p catalog --test speed places -- --ignored --nocapture
```

By hand: follow [Load products from a file](../../docs/guides/load-products.md) with a shop that has a category "Clothes",
a market and a second language. Send the file twice. The second answer says `unchanged` for every line.
