# Find products

The module `search` keeps a **product index**: how each product looks in each channel and language, ready to read. The worker
updates it a moment after every change. This guide is for developers of storefronts, and for staff who wonder why a product
is not in a shop.

## Lists for shoppers

Everybody can read the products of an open channel, without a key:

```bash
curl "http://127.0.0.1:4000/v1/search/products?channel=eu_web&language=fr&category=5&words=canape&limit=24"
```

```json
{
  "items": [
    {
      "id": "9",
      "name": "Canapé",
      "image": {"address": "/files/4f...", "width": 1200, "height": 800, "copies": [], "text": "A red sofa"},
      "price": {"amount": "499.00", "currency": "EUR"},
      "price_varies": true
    }
  ],
  "next": "5b0e..."
}
```

For the next page, send the same request with `after` and the text in `next`. All fields are optional. Without a channel, the products of `default` are
there, and a wrong code is answered with 404.

- **`category`** also finds the products of the categories inside it.
- **`words`** finds the beginning of words in names and SKUs: `can rou` finds "Canapé rouge". All words must match.
- **`sort`** is `place` (the order of staff in a category), `name`, `newest`, `lowest_price` or `highest_price`.
- **`price`** in the answer is the lowest price for one piece among the variants for sale, in the market of the channel. If
  `price_varies` is true, another variant costs more, so write "from EUR 499.00". If `price` is `null`, nobody can buy the product.

## Filters

```bash
curl -G "http://127.0.0.1:4000/v1/search/products" -d channel=eu_web \
  --data-urlencode "attributes=material:leather,cotton;width:..200" --data-urlencode "options=Colour:Red;Size:M"
```

This finds products in leather **or** cotton, **and** up to 200 wide, which have a variant that is red **and** in size M.

- Attributes have their code, and choices too. Options have their names and values in the main language.
- Numbers and dates can be from one value to another: `10..200`, `10..`, `..200`. Both ends belong to it.
- Yes or no is `foldable:true`.
- Write `\` before `;`, `:`, `,` or `\` in a name or value: `Size:1\,5 l`.
- **A price** has its own field: `price=10..20`, `price=..20` or `price=10..`, in the currency of the market. One variant must have this price
  **and** the options. The price in the answer stays the lowest one of the product, also if that is another variant.
- Only public attributes can be filters, and not those with free texts.

All fields, limits and errors are in the contracts for [filters](../../specs/027-search-filters/contracts/http.md) and
[prices](../../specs/033-prices-in-index/contracts/http.md).

## Open one product

```bash
curl "http://127.0.0.1:4000/v1/search/products/9?channel=eu_web"
```

The answer has the name, the image, the public attributes, and each variant with its `id`, options and price for one piece. The cart needs the `id` of a variant.

## Show prices on a product page

Ask for up to 100 variants of a channel. Nobody has to sign in:

```bash
curl "http://127.0.0.1:4000/v1/pricing/channels/eu_web/prices?variants=11,12&quantity=1"
```

- `price` is for one piece, and `total` for the quantity. Ask again when the shopper changes the quantity, because larger ones can be cheaper.
- `former` is the price before a reduction. If it is `null`, do not show a reduction.
- If `price` is `null`, nobody can buy the variant here.
- **If a customer is signed in, send the session**, as for the cart. Then the prices are those of their [group](set-prices.md#prices-for-a-customer-group).
  Lists have the prices for everybody. Do not keep an answer with a session for other visitors.

## Show the filters beside a list

Ask for the filters with the same fields as the list, but without `sort`, `after` and `limit`:

```bash
curl "http://127.0.0.1:4000/v1/search/filters?channel=eu_web&language=fr&category=5&options=Colour:Red"
```

```json
{
  "products": 12,
  "price": {"products": 12, "from": {"amount": "199.00", "currency": "EUR"}, "to": {"amount": "1299.00", "currency": "EUR"}},
  "attributes": [
    {"code": "material", "name": "Matière", "kind": "choice", "unit": null,
      "values": [{"value": "leather", "name": "Cuir", "products": 9}]},
    {"code": "width", "name": "Largeur", "kind": "number", "unit": "cm", "products": 12, "from": "80", "to": "240.5"}
  ],
  "options": [
    {"option": "Colour", "name": "Couleur", "more": false,
      "values": [{"value": "Red", "name": "Rouge", "products": 12}, {"value": "Blue", "name": "Bleu", "products": 4}]}
  ]
}
```

- **Show `name`, and send `code`, `option` and `value`.** Those are the same in every language.
- **A number says how long the list would be** with this value instead of the others chosen for the same attribute or option. So the
  shopper still sees 4 blue products after choosing red.
- **`price` is the range to choose from.** It stays the same when the shopper chooses a part of it.
- **Values without products are not there.** Your program knows which filters are chosen, and shows them anyway.
- **Ask for the list and the filters at the same time,** and show the list first. Counting looks at every product of a list. With
  200,000 products in a shop, it takes about 0.1 seconds for a category with 5,000 of them, but 2 seconds for all.
- The next page of a list has the same filters. Do not ask again.

The [contract](../../specs/028-filter-counts/contracts/http.md) has the details.

## See what the index has

You need a key with the permission `catalog.view`, see [Control access](control-access.md).

```bash
curl -H "Authorization: Bearer $KEY" http://127.0.0.1:4000/v1/admin/search/products/1
```

```json
{
  "id": "1",
  "looks": [{"channel": "eu_web", "language": null, "name": "Sofa", "attributes": {"material": "Leather"}}],
  "variants": [{"id": "1", "sku": "SOFA", "options": {}, "attributes": {}}],
  "categories": [{"id": "1", "place": null}, {"id": "2", "place": "0"}]
}
```

There is one look for each channel and language. A `place` of `null` means that the product is only in a category inside this one.

## Why is a product not there?

If the lists say that there is no such **channel**, the channel or its market is closed. If only a product is missing, ask what
the index has, as above. If the answer is `404`, check these in this order:

1. Is the product `active`? See `GET /v1/admin/catalog/products/1`.
2. Is one of its variants `for_sale`? It is in the same answer.
3. Does a channel offer it? See `GET /v1/admin/catalog/products/1/offers`.

If all of this is right, look at `readers` and `indexes` in `/status` on the operator address. Does `search.products` have
changes that wait for long? Is a worker running?

If a **price** is missing or wrong, ask for the price that counts, see [Set prices](set-prices.md#price-lists). Sales begin and end in the lists at the
right second by themselves.

If a **value** is missing, its attribute is not public or is archived. If a **category** is missing, it is hidden, or one above
it is.

## Good to know

- **The index has closed channels too,** so that everything is there when you open one. `for_sale` in the offers of a product
  also says whether the channel is open.
- **If the answer is `503`,** the index is being built for the first time. The lists also answer so after an update that changes
  what the index has. The new content is built when the last worker of the old version has stopped, and not sooner than a
  minute after the last rebuild.
- **A search has no order by the best match,** and misspelled words find nothing.
- **Each sender has a limit for its requests,** see [Open a shop to the internet](open-to-the-internet.md).
- **After you take a module with a delivery kind out of your project,** run `ecomminux indexes rebuild search.products`.

- **Lists and filters are kept in memory** and made again when something on them changes. After the index has a change, it can take one
  more second until every shopper sees it. An answer has an `ETag`. Send it with `If-None-Match`, and the answer is
  `304` without content if nothing has changed. Browsers do this by themselves.

## For developers

- The index is made as in [Keep an index](keep-an-index.md). `modules/search/src/index.rs` is a full example.
- To keep your own copy of the products, use `shop_products` and `shop_changes` from `catalog::api`. The second one knows which
  products look different after a change, for example when somebody hides a category.
- The exact entries in the change log are in the [contract](../../specs/025-product-index/contracts/changes.md).

## For staff

Staff also find products that shoppers cannot see, such as drafts, by the beginning of words in the name:

```bash
curl -H "Authorization: Bearer $KEY" "http://127.0.0.1:4000/v1/admin/catalog/products?find=blue+shi&state=draft"
```

It can be sent with `state` and `type`. Archived products come only with `state=archived`. For one exact product, use `sku` instead.
