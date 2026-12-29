# Quickstart: Base prices

```bash
cargo test -p pricing
cargo test --release -p pricing --test speed -- --ignored --nocapture
```

By hand, with a market and a product, see [Sell in markets](../../docs/guides/sell-in-markets.md):

```bash
echo '{"sku": "TS-S", "prices": {"eu": {"amount": "19.90", "currency": "EUR"}}}' > prices.jsonl
curl -X POST http://127.0.0.1:4000/v1/admin/pricing/base-prices -H "Authorization: Bearer $KEY" \
  -H "Content-Type: application/jsonl" --data-binary @prices.jsonl
curl -H "Authorization: Bearer $KEY" http://127.0.0.1:4000/v1/admin/pricing/markets/1/missing-prices
```
