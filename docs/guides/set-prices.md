# Set prices

A variant has a **base price** in each [market](sell-in-markets.md), in the currency of that market. This guide is for developers of clients, and of
modules that need prices.

**In the [admin](run-the-admin.md)**, the page of a product shows its prices, and "Set prices" changes them for one market. "Missing prices" in the menu
lists what a market could sell if it had a price. Price lists still need the API.

You need a key with the permissions `pricing.view` and `pricing.edit`, see [Control access](control-access.md).

**1. Set prices** of up to 1,000 variants in one market. Either all are saved or none:

```bash
curl -X PUT http://127.0.0.1:4000/v1/admin/pricing/markets/2/base-prices \
  -H "Authorization: Bearer $KEY" -H "Idempotency-Key: prices-1" -H "Content-Type: application/json" \
  -d '{"prices": [{"variant": "11", "price": {"amount": "19.90", "currency": "EUR"}}]}'
```

**2. Read them**, with their versions:

```bash
curl -H "Authorization: Bearer $KEY" http://127.0.0.1:4000/v1/admin/pricing/products/4/base-prices
```

**3. Change a price.** Send the `version` that you have read. If somebody has changed the price since then, the answer is `409`. Read it again.

```bash
curl -X PUT http://127.0.0.1:4000/v1/admin/pricing/markets/2/base-prices \
  -H "Authorization: Bearer $KEY" -H "Idempotency-Key: prices-2" -H "Content-Type: application/json" \
  -d '{"prices": [{"variant": "11", "price": {"amount": "17.90", "currency": "EUR"}, "version": "1"}]}'
```

**4. Before you open a market**, look for variants without a price:

```bash
curl -H "Authorization: Bearer $KEY" http://127.0.0.1:4000/v1/admin/pricing/markets/2/missing-prices
```

## Load a file

If another program has your prices, send them all, by SKU and the code of the market. Do it again whenever something has changed:

```bash
cat > prices.jsonl <<END
{"sku": "TS-S", "prices": {"eu": {"amount": "19.90", "currency": "EUR"}, "jp": {"amount": "3200", "currency": "JPY"}}}
{"sku": "TS-M", "prices": {"eu": null}}
END
curl -X POST http://127.0.0.1:4000/v1/admin/pricing/base-prices \
  -H "Authorization: Bearer $KEY" -H "Content-Type: application/jsonl" --data-binary @prices.jsonl
```

The answer has a result for each line, as in [Load products](load-products.md). Load the products first.

All requests and errors are in the [contract](../../specs/031-base-prices/contracts/http.md).

## Price lists

A **price list** has other prices for one market, for some time or from a quantity on. **The lowest price counts**, so a list can make a variant cheaper,
but never dearer.

**1. Add a list** for a sale. Times are in UTC. Without `starts_at` it is a draft, and without `ends_at` it has no end:

```bash
curl -X POST http://127.0.0.1:4000/v1/admin/pricing/price-lists \
  -H "Authorization: Bearer $KEY" -H "Idempotency-Key: list-1" -H "Content-Type: application/json" \
  -d '{"market": "2", "name": "Weekend", "starts_at": "2027-01-08T00:00:00Z", "ends_at": "2027-01-11T00:00:00Z"}'
```

**2. Set its prices**, up to 1,000 in one request. `quantity` says from how many pieces on a price counts. Without it, that is one:

```bash
curl -X PUT http://127.0.0.1:4000/v1/admin/pricing/price-lists/1/prices \
  -H "Authorization: Bearer $KEY" -H "Idempotency-Key: list-2" -H "Content-Type: application/json" \
  -d '{"prices": [{"variant": "11", "price": {"amount": "15.90", "currency": "EUR"}},
                  {"variant": "11", "price": {"amount": "12.90", "currency": "EUR"}, "quantity": 10}]}'
```

**3. See what a buyer will pay** during the sale. Leave `at` out for now:

```bash
curl -H "Authorization: Bearer $KEY" \
  "http://127.0.0.1:4000/v1/admin/pricing/markets/2/variants/11/price?quantity=1&at=2027-01-09T12:00:00Z"
```

The answer has the `price` of one piece, the `total`, the `list` that it comes from, the `former` price, and the `reasons` for the price, in order.

**The former price** is the lowest price for one piece in the 30 days before the sale. Shops in the European Union must show this one when they announce a reduction. If it is
`null`, do not show a reduction. The shop knows only prices that were set here, and only since it has price lists. This is not legal advice, so ask a lawyer about your country.

- **To end a sale early,** send its `starts_at` again with an `ends_at` that is over.
- **A running list cannot start at another time in the past.** That would change what buyers have seen.
- **A new price in a running sale begins a new reduction** for this variant. The first sale price is then its former price.

All requests and errors are in the [contract](../../specs/032-price-lists/contracts/http.md), and `total` and `reasons` in [this one](../../specs/034-price-calculation/contracts/http.md).

## Prices for a customer group

A price list can be for one [group](customer-groups.md), such as Wholesale. Add its ID. It never changes:

```bash
curl -X POST http://127.0.0.1:4000/v1/admin/pricing/price-lists \
  -H "Authorization: Bearer $KEY" -H "Idempotency-Key: list-3" -H "Content-Type: application/json" \
  -d '{"market": "2", "group": "2", "name": "Wholesale", "starts_at": "2027-01-01T00:00:00Z"}'
```

Set its prices as in every list. To see what the group pays, add `group=2` to the question for a price.

- **The lowest price still counts.** If there is a sale for everybody that is cheaper, the group also gets it.
- **Customers see and pay the price when they are signed in,** on the product page, in the cart and in the total.
- **Lists of products and the search have the prices for everybody.** For somebody who is signed in, ask for
  [their prices](find-products.md#show-prices-on-a-product-page) with their session, and show those.
- **A guest is not in General.** A list for General is a price for everybody who signs in.

## Good to know

- **No price is not zero.** `null` removes a price, and then nobody can buy the variant there. Zero means free.
- **A price can have 6 decimals,** such as USD 0.0125 for a screw. Only the total is rounded.
- **The file wins over staff** for the prices that it contains. Markets that it does not name stay as they are.
- **Nothing is converted.** Each market needs its own prices.
- **Shoppers see them in the [lists](find-products.md)** within two seconds. A sale begins and ends there at its time, also if no worker is running.
  For a product page, see [Show prices](find-products.md#show-prices-on-a-product-page).
- **Your own rules**, such as rounding to 5 cents, are in [Change prices with a rule](change-prices.md).

## For developers of modules

```rust
use pricing::api::base_prices;

let prices = base_prices(tx.db(), market, &[variant]).await?;
```

To sell something, use `current_prices`, which also knows the price lists. It takes variants with quantities:

```rust
use pricing::api::{buyer_group, current_prices};

let group = buyer_group(&database, caller).await?;
let prices = current_prices(&database, market, group, &[(variant, 10)], None).await?;
```

- `None` means that there is no price. Refuse to sell the variant.
- `total` is the price for the quantity, rounded once. Do not multiply `price` yourself.
- `reasons` say how the price came about. Keep them with an order, but do not show them to shoppers.
- To keep a copy, [follow](follow-changes.md) the kind `pricing.variant`. Its ID is the one of the variant. Also follow `pricing.price_list`.
  `price_changes` finds the variants of both. `price_offers` reads their prices, and its `periods` gives them from now on with the time of each, because
  nothing is written when a sale begins. The module `search` is an example.
