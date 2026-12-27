# Quickstart: Shipping rates

You need Docker and Rust 1.94 or newer.

```bash
docker compose up --wait postgres
export DATABASE_URL=postgres://postgres:postgres@127.0.0.1:54320/postgres
```

1. **The rules**: `cargo test -p shipping`. Expected: all pass, with 10,000 random requests.
2. **The speed**: `cargo test --release -p shipping --test speed -- --ignored --nocapture`. Expected: less than 50 ms.
3. **The service**: `cargo run --bin ecomminux -- services`. Expected: `shipping.rates`, not replaced.
4. **By hand**: follow `docs/guides/offer-shipping.md`.
