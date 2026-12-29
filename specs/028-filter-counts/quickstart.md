# Quickstart: Filter counts

```bash
cargo test -p search --test count --test random_lists
cargo test --release -p search --test speed counts_are_fast -- --ignored --nocapture
```

By hand, in a shop with an open channel: `curl "http://127.0.0.1:4000/v1/search/filters?channel=eu_web"`. No key is needed.
