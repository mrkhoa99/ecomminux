# Contract: HTTP

It adds to the contracts of [C1](../../010-products/contracts/http.md), [C2](../../011-custom-attributes/contracts/http.md)
and [C4](../../013-markets-channels/contracts/http.md), and follows the same rules.

| Request | Permission | Answer |
|---|---|---|
| `POST /v1/admin/catalog/languages` | `catalog.manage_markets` | `{"id": "2", "version": "1"}` |
| `PATCH /v1/admin/catalog/languages/{id}` | `catalog.manage_markets` | the same, with the new version |
| `DELETE /v1/admin/catalog/languages/{id}` | `catalog.manage_markets` | `{"id": "2"}` |
| `GET /v1/admin/catalog/languages` | `catalog.view` | a page |
| `PATCH /v1/admin/catalog/products/{id}/special-values` | `catalog.edit` | `{"id": "9", "version": "41"}`, with the ID of the product |
| `GET /v1/admin/catalog/products/{id}/special-values` | `catalog.view` | a page with all special values |
| `GET /v1/admin/catalog/products/{id}/values?channel=eu_web&language=fr` | `catalog.view` | what a reader gets, and where it comes from |
| `GET /v1/admin/catalog/channels/{channel}/products?language=fr` | `catalog.view` | as before, but with the names for this channel and language |
| `GET /v1/admin/catalog/products?without_name_in=fr` | `catalog.view` | products that have no French name for everywhere |

## Languages

```json
{"code": "fr", "name": "French"}
```

The first one is the main language: `"main": true` in the list. An edit has `version`, and `name` or `"main": true`.
The other language is then no longer the main one.

## Save special values

```json
{
  "market": "2", "language": "fr", "version": "40",
  "name": "Canapé", "description": "", "attributes": {"material": "Lin", "care": null}
}
```

- Send `market`, `channel` or neither. Without both, the values count everywhere, and a language is needed.
- Without `language`, the values are in the main language.
- `version` is the one in the list of special values. Leave it out if there was nothing for this place and language.
- Only what is sent is changed. An empty text, or `null` for an attribute, takes a value back.
- The answer has `"version": null` if nothing is left.

## All special values

```json
{
  "items": [
    {"market": "2", "channel": null, "language": "fr", "version": "41",
     "name": "Canapé", "description": null, "attributes": {"material": "Lin"}}
  ],
  "next": null
}
```

`market`, `channel` and `language` can be sent to get only those. `language` is `null` only if the shop has no languages.

## What a reader gets

```json
{
  "id": "9",
  "name": {"value": "Canapé", "market": "2", "channel": null, "language": "fr"},
  "description": {"value": "A sofa for three.", "market": null, "channel": null, "language": "en"},
  "attributes": {
    "weight": {"value": "42.5", "market": null, "channel": null, "language": null}
  }
}
```

- Without a market and a channel, the value counts everywhere. In the main language, this is the normal value.
- Without `channel` in the request, only values for everywhere are used. Without `language`, the main one is used.
- `language` is `null` for a value that is not a text, and if the shop has no languages.
- A language that the shop does not have is refused with the code `unknown`.
