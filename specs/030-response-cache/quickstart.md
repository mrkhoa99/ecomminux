# Quickstart: Response cache

```bash
cargo test -p search --test cache --test random_cache
cargo test --release -p search --test speed -- --ignored --nocapture
```

By hand:

```bash
curl -i 'http://127.0.0.1:4000/v1/search/products?channel=eu_web'
curl -i 'http://127.0.0.1:4000/v1/search/products?channel=eu_web' -H 'If-None-Match: "<the ETag>"'
curl http://127.0.0.1:4001/status   # `cache` counts what was found and made
```
