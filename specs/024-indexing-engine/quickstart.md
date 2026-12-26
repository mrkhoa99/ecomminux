# Quickstart: Indexing engine

```bash
cargo test -p ecomminux-worker --test indexes
cargo test -p ecomminux-kernel --lib registry
cargo test --release -p ecomminux-worker --test indexes -- --ignored --nocapture
```

By hand: follow [Keep an index](../../docs/guides/keep-an-index.md). Then run `ecomminux indexes rebuild people.search`,
and look at `/status` meanwhile.
