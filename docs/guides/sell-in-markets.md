# Sell in markets

A **market** is where a shop sells, such as "Europe" with the euro. A **channel** is how it sells there, such as the
website or an app. This guide is for developers of clients.

You need a key with the permissions `catalog.manage_markets` and `catalog.edit`, see
[Control access](control-access.md).

**1. Add a market with a channel.** The codes and the currency never change, so choose them with care:

```bash
curl -X POST http://127.0.0.1:4000/v1/catalog/markets \
  -H "Authorization: Bearer $KEY" -H "Idempotency-Key: add-eu" -H "Content-Type: application/json" \
  -d '{"code": "eu", "name": "Europe", "currency": "EUR", "countries": ["DE", "FR"]}'

curl -X POST http://127.0.0.1:4000/v1/catalog/channels \
  -H "Authorization: Bearer $KEY" -H "Idempotency-Key: add-eu-web" -H "Content-Type: application/json" \
  -d '{"code": "eu_web", "name": "EU website", "market": "1"}'
```

**2. Take a product out of the market**, but keep it on the website:

```bash
curl -X PUT http://127.0.0.1:4000/v1/catalog/offers \
  -H "Authorization: Bearer $KEY" -H "Idempotency-Key: heater-1" -H "Content-Type: application/json" \
  -d '{"market": "1", "products": ["9"], "offered": "no"}'

curl -X PUT http://127.0.0.1:4000/v1/catalog/offers \
  -H "Authorization: Bearer $KEY" -H "Idempotency-Key: heater-2" -H "Content-Type: application/json" \
  -d '{"channel": "1", "products": ["9"], "offered": "yes"}'
```

**3. Check the result**, and then open both. A new market or channel is closed:

```bash
curl -H "Authorization: Bearer $KEY" http://127.0.0.1:4000/v1/catalog/channels/1/products
curl -H "Authorization: Bearer $KEY" http://127.0.0.1:4000/v1/catalog/products/9/offers

curl -X PATCH http://127.0.0.1:4000/v1/catalog/markets/1 \
  -H "Authorization: Bearer $KEY" -H "Idempotency-Key: open-eu" -H "Content-Type: application/json" \
  -d '{"version": "1", "open": true}'

curl -X PATCH http://127.0.0.1:4000/v1/catalog/channels/1 \
  -H "Authorization: Bearer $KEY" -H "Idempotency-Key: open-eu-web" -H "Content-Type: application/json" \
  -d '{"version": "1", "open": true}'
```

All requests are in the [contract](../../specs/013-markets-channels/contracts/http.md).

## Good to know

- **The first setting that exists decides:** the one of the channel, then that of the market, then `offers_all` of the
  market.
- **`offers_all: false`** is for a market with only a few products. New products then stay out until somebody chooses them.
- **Each market has its own prices,** see [Set prices](set-prices.md). Look for missing ones before you open it.
- **`offered` is not `for_sale`.** A product is for sale if it is also active, and the channel and its market are open.
- **One request changes up to 1,000 products** of one market or channel.
- **Follow three kinds of changes** if you keep a copy: `catalog.market`, `catalog.channel` and `catalog.product`, see
  [Follow changes](follow-changes.md). Opening a market changes many products, but has only one entry.
