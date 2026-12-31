# Sell in markets

A **market** is where a shop sells, such as "Europe" with the euro. A **channel** is how it sells there, such as the
website or an app. This guide is for developers of clients.

**In the [admin](run-the-admin.md)**, "Markets" has all markets. The page of a market has its settings, its channels, the locations that send its orders, and
its tax, shipping, payment methods and seller. It also opens or closes the market. Which products a market offers still needs the API.

You need a key with the permissions `catalog.manage_markets` and `catalog.edit`, see
[Control access](control-access.md).

## The default channel

A new shop has a market and a channel with the code `default`, both closed. The market sells in US dollars, to every country that no other
market has. The main language is English. For one website, you need no more:

```bash
curl -X PATCH http://127.0.0.1:4000/v1/admin/catalog/markets/1 \
  -H "Authorization: Bearer $KEY" -H "Idempotency-Key: open-1" -H "Content-Type: application/json" \
  -d '{"version": "1", "currency": "EUR", "open": true}'

curl -X PATCH http://127.0.0.1:4000/v1/admin/catalog/channels/default \
  -H "Authorization: Bearer $KEY" -H "Idempotency-Key: open-2" -H "Content-Type: application/json" \
  -d '{"version": "1", "open": true}'
```

**Choose the currency first.** After the first price, promotion, shipping method or order, it cannot change any more, and the answer is 422
`in_use`.

**Choose the time zone too**, with `"time_zone": "Europe/Paris"` in the same request. Otherwise orders and invoices show their dates in UTC, and an order keeps the time zone
of its day, see [Show times](show-times.md).

If your shop has other channels and does not need this one, leave it closed.

## More markets

**1. Add a market with a channel.** The codes never change, so choose them with care:

```bash
curl -X POST http://127.0.0.1:4000/v1/admin/catalog/markets \
  -H "Authorization: Bearer $KEY" -H "Idempotency-Key: add-eu" -H "Content-Type: application/json" \
  -d '{"code": "eu", "name": "Europe", "currency": "EUR", "countries": ["DE", "FR"]}'

curl -X POST http://127.0.0.1:4000/v1/admin/catalog/channels \
  -H "Authorization: Bearer $KEY" -H "Idempotency-Key: add-eu-web" -H "Content-Type: application/json" \
  -d '{"code": "eu_web", "name": "EU website", "market": "2"}'
```

**2. Take a product out of the market**, but keep it on the website:

```bash
curl -X PUT http://127.0.0.1:4000/v1/admin/catalog/offers \
  -H "Authorization: Bearer $KEY" -H "Idempotency-Key: heater-1" -H "Content-Type: application/json" \
  -d '{"market": "2", "products": ["9"], "offered": "no"}'

curl -X PUT http://127.0.0.1:4000/v1/admin/catalog/offers \
  -H "Authorization: Bearer $KEY" -H "Idempotency-Key: heater-2" -H "Content-Type: application/json" \
  -d '{"channel": "eu_web", "products": ["9"], "offered": "yes"}'
```

**3. Check the result**, and then open both. A new market or channel is closed:

```bash
curl -H "Authorization: Bearer $KEY" http://127.0.0.1:4000/v1/admin/catalog/channels/eu_web/products
curl -H "Authorization: Bearer $KEY" http://127.0.0.1:4000/v1/admin/catalog/products/9/offers

curl -X PATCH http://127.0.0.1:4000/v1/admin/catalog/markets/2 \
  -H "Authorization: Bearer $KEY" -H "Idempotency-Key: open-eu" -H "Content-Type: application/json" \
  -d '{"version": "1", "open": true}'

curl -X PATCH http://127.0.0.1:4000/v1/admin/catalog/channels/eu_web \
  -H "Authorization: Bearer $KEY" -H "Idempotency-Key: open-eu-web" -H "Content-Type: application/json" \
  -d '{"version": "1", "open": true}'
```

The country of a market leaves the default market by itself.

All requests are in the contracts of [markets](../../specs/013-markets-channels/contracts/http.md) and of
[channel codes](../../specs/075-channel-codes/contracts/http.md).

## In a storefront

A storefront names its channel by the code in each request, such as `/v1/cart/channels/eu_web`. The code is the same in your test shop and in
the real one. It is not a language: `channel=eu_web&language=fr` is the European website in French.

Without a key, it can ask for the currency and the languages of an open channel:

```bash
curl http://127.0.0.1:4000/v1/catalog/open-channels/eu_web
```

```json
{"code": "eu_web", "name": "EU website", "currency": "EUR", "languages": [{"code": "en", "main": true}], "time_zone": "Europe/Paris"}
```

## In a module

- A request has a `ChannelCode`. `open_market` and `open_channel` of `catalog::api` find the channel, and refuse one that is closed.
- **Save the ID in your tables.** `channel_codes` gives the codes back for an answer.
- **If your module saves amounts for a market,** add a check at `BEFORE_CHANGE_CURRENCY`, and read the currency with `markets` in the
  transaction of your command.

## Good to know

- **Only settings use the ID of a channel,** such as `catalog.channel:2`. It is in the list of channels.
- **The first setting that exists decides:** the one of the channel, then that of the market, then `offers_all` of the
  market.
- **`offers_all: false`** is for a market with only a few products. New products then stay out until somebody chooses them.
- **Each market has its own prices,** see [Set prices](set-prices.md). Look for missing ones before you open it.
- **`offered` is not `for_sale`.** A product is for sale if it is also active, and the channel and its market are open.
- **One request changes up to 1,000 products** of one market or channel.
- **Follow three kinds of changes** if you keep a copy: `catalog.market`, `catalog.channel` and `catalog.product`, see
  [Follow changes](follow-changes.md). Opening a market changes many products, but has only one entry.
