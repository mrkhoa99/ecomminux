# Quickstart: Tagged cache

```bash
cargo test -p ecomminux-kernel --test cache
cargo test --release -p ecomminux-kernel --test cache_speed -- --ignored --nocapture
```

By hand: start the program, and look at `cache` in `curl http://127.0.0.1:4001/status`.
