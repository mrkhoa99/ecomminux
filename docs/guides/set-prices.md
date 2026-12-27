# Set prices

A variant has a **base price** in each [market](sell-in-markets.md), in the currency of that market. This guide is for developers of clients, and of
modules that need prices.

You need a key with the permissions `pricing.view` and `pricing.edit`, see [Control access](control-access.md).

**1. Set prices** of up to 1,000 variants in one market. Either all are saved or none:

```bash
curl -X PUT http://127.0.0.1:4000/v1/pricing/markets/1/base-prices \
  -H "Authorization: Bearer $KEY" -H "Idempotency-Key: prices-1" -H "Content-Type: application/json" \
  -d '{"prices": [{"variant": "11", "price": {"amount": "19.90", "currency": "EUR"}}]}'
```

**2. Read them**, with their versions:

```bash
curl -H "Authorization: Bearer $KEY" http://127.0.0.1:4000/v1/pricing/products/4/base-prices
```

**3. Change a price.** Send the `version` that you have read. If somebody has changed the price since then, the answer is `409`. Read it again.

```bash
curl -X PUT http://127.0.0.1:4000/v1/pricing/markets/1/base-prices \
  -H "Authorization: Bearer $KEY" -H "Idempotency-Key: prices-2" -H "Content-Type: application/json" \
  -d '{"prices": [{"variant": "11", "price": {"amount": "17.90", "currency": "EUR"}, "version": "1"}]}'
```

**4. Before you open a market**, look for variants without a price:

```bash
curl -H "Authorization: Bearer $KEY" http://127.0.0.1:4000/v1/pricing/markets/1/missing-prices
```

## Load a file

If another program has your prices, send them all, by SKU and the code of the market. Do it again whenever something has changed:

```bash
cat > prices.jsonl <<END
{"sku": "TS-S", "prices": {"eu": {"amount": "19.90", "currency": "EUR"}, "jp": {"amount": "3200", "currency": "JPY"}}}
{"sku": "TS-M", "prices": {"eu": null}}
END
curl -X POST http://127.0.0.1:4000/v1/pricing/base-prices \
  -H "Authorization: Bearer $KEY" -H "Content-Type: application/jsonl" --data-binary @prices.jsonl
```

The answer has a result for each line, as in [Load products](load-products.md). Load the products first.

All requests and errors are in the [contract](../../specs/031-base-prices/contracts/http.md).

## Good to know

- **No price is not zero.** `null` removes a price, and then nobody can buy the variant there. Zero means free.
- **A price can have 6 decimals,** such as USD 0.0125 for a screw. Only the total is rounded.
- **The file wins over staff** for the prices that it contains. Markets that it does not name stay as they are.
- **Nothing is converted.** Each market needs its own prices.
- **Shoppers do not see these prices yet.** The specs P3 and P4 bring them to the shop.

## For developers of modules

```rust
use pricing::api::base_prices;

let prices = base_prices(tx.db(), market, &[variant]).await?;
```

- `None` means that there is no price. Refuse to sell the variant.
- `UnitPrice::total` gives the price of a quantity, rounded once.
- To keep a copy, [follow](follow-changes.md) the kind `pricing.variant`. Its ID is the one of the variant.
