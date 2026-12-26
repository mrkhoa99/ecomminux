# Quickstart: Full product rebuild

```bash
cargo test -p ecomminux-worker --test indexes
cargo test --release -p search --test speed a_large -- --ignored --nocapture
```

The second one makes 200,000 products, which needs about a minute. `ECOMMINUX_TEST_PRODUCTS=1000000` makes more.
