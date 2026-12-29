# Contract: HTTP

It adds to the [contract of C1](../../010-products/contracts/http.md), and follows the same rules.

| Request | Permission | Answer |
|---|---|---|
| `POST /v1/admin/catalog/markets`, `POST /v1/admin/catalog/channels` | `catalog.manage_markets` | `{"id": "1", "version": "1"}` |
| `PATCH /v1/admin/catalog/markets/{id}`, `PATCH /v1/admin/catalog/channels/{channel}` | `catalog.manage_markets` | the same, with the new version |
| `PUT /v1/admin/catalog/offers` | `catalog.edit` | `{"changed": 2}` |
| `GET /v1/admin/catalog/markets`, `GET /v1/admin/catalog/channels` | `catalog.view` | a page |
| `GET /v1/admin/catalog/channels/{channel}/products` | `catalog.view` | a page of active products that the channel offers |
| `GET /v1/admin/catalog/products/{id}/offers` | `catalog.view` | every market and channel, with the result |

## Markets and channels

```json
{"code": "eu", "name": "Europe", "currency": "EUR", "countries": ["DE", "FR"], "offers_all": true, "open": false}
```

```json
{"code": "eu_web", "name": "EU website", "market": "1", "open": false}
```

Without `offers_all`, it is `true`. Without `open`, it is `false`. An edit has `version` and only what changes: `name`,
`countries` (the complete new list, saved in the order of the alphabet), `currency`, `rest`, `offers_all` or `open`, see [C17](../../075-channel-codes/contracts/http.md) for the first two. `GET /channels?market=1` gives those of one market.

## Offer products, or not

```json
{"market": "2", "products": ["9", "4"], "offered": "no"}
```

- Send `market` or `channel`, not both.
- `offered` is `yes`, `no`, or `default`, which removes the setting.
- `changed` is the number of products whose setting is now different.

## Where a product is for sale

```json
{
  "items": [
    {
      "market": "1", "setting": "no",
      "channels": [
        {"channel": "eu_web", "setting": "yes", "offered": true, "for_sale": true},
        {"channel": "eu_app", "setting": "default", "offered": false, "for_sale": false}
      ]
    }
  ]
}
```

`offered` is the result of the settings. `for_sale` also needs an active product, an open channel and an open market.
