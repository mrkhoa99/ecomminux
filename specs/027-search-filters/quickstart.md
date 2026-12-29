# Quickstart: Search and filters

```bash
cargo test -p search --test list --test random_lists
cargo test --release -p search --test speed lists_are_fast -- --ignored --nocapture
```

By hand, in a shop with an open channel: `curl "http://127.0.0.1:4000/v1/search/products?channel=eu_web&words=sofa"`. No key is needed.
