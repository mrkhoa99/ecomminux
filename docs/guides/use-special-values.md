# Use special values

A product has one name, one description and one value for each attribute. These are its **normal values**. With **special
values**, a market, a channel or a language gets its own. This guide is for developers of clients.

You need a key with the permissions `catalog.manage_markets`, `catalog.view` and `catalog.edit`, see
[Control access](control-access.md). A market and the channel `eu_web` must exist, see [Sell in markets](sell-in-markets.md).

**1. Use another name in one market:**

```bash
curl -X PATCH http://127.0.0.1:4000/v1/admin/catalog/products/9/special-values \
  -H "Authorization: Bearer $KEY" -H "Idempotency-Key: couch-1" -H "Content-Type: application/json" \
  -d '{"market": "2", "name": "Couch"}'
```

**2. Add languages.** The first one is the main language, in which your normal values are:

```bash
curl -X POST http://127.0.0.1:4000/v1/admin/catalog/languages \
  -H "Authorization: Bearer $KEY" -H "Idempotency-Key: add-en" -H "Content-Type: application/json" \
  -d '{"code": "en", "name": "English"}'

curl -X POST http://127.0.0.1:4000/v1/admin/catalog/languages \
  -H "Authorization: Bearer $KEY" -H "Idempotency-Key: add-fr" -H "Content-Type: application/json" \
  -d '{"code": "fr", "name": "French"}'
```

**3. Translate a product**, and see which ones have no French name yet:

```bash
curl -X PATCH http://127.0.0.1:4000/v1/admin/catalog/products/9/special-values \
  -H "Authorization: Bearer $KEY" -H "Idempotency-Key: couch-2" -H "Content-Type: application/json" \
  -d '{"language": "fr", "name": "Canapé"}'

curl -H "Authorization: Bearer $KEY" "http://127.0.0.1:4000/v1/admin/catalog/products?without_name_in=fr"
```

**4. Read what a shopper gets**, and where each value comes from:

```bash
curl -H "Authorization: Bearer $KEY" "http://127.0.0.1:4000/v1/admin/catalog/products/9/values?channel=eu_web&language=fr"
```

All requests are in the [contract](../../specs/015-market-values/contracts/http.md).

## Good to know

- **The language comes first, then the place.** The first value that exists is used: French in the channel, in the market
  and everywhere, then the main language in the channel, in the market and everywhere.
- **Each field is looked up on its own.** A French name can be shown with an English description.
- **An empty text takes a value back.** For an attribute, send `null`. A field cannot be hidden in one place.
- **Send `version` to change special values that exist.** It is in `GET /products/9/special-values`, and each place and
  language has its own. So a translator and an editor do not stop each other.
- **Only texts have a language.** A number or a choice can differ by market and channel.
- **The main language can be changed only while there are no translations.** No text moves. It only says in which language
  the normal values are.
- **Follow `catalog.product` and `catalog.language`** if you keep a copy, see [Follow changes](follow-changes.md). The action
  is `values_changed`, and the version of the product stays the same.
- **A module that checks products** must also use the place `catalog.before_save_special_values`, see
  [Add a hook](add-a-hook.md). `catalog.before_save_product` gets only the normal values.
