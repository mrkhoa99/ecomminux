# HTTP Contract: Search and filters

## `GET /v1/search/products`

Needs no permission.

```http
GET /v1/search/products?channel=eu_web&language=fr&category=5&words=canape&attributes=material:leather,cotton;width:..200&options=Colour:Red&sort=name&limit=24
```

```json
{
  "items": [
    {
      "id": "9",
      "name": "Canapé",
      "image": {"address": "/files/4f...", "width": 1200, "height": 800, "copies": [], "text": "A red sofa"}
    }
  ],
  "next": "5b0e..."
}
```

`image` is `null` if the product has none. Pages work as in every [list](../../008-http-api-rules/contracts/http.md).

| Field | Meaning |
|---|---|
| `channel` | The code of the channel. Without it, `default` |
| `language` | A language of the shop. Without it, the main one |
| `category` | The ID of a category. With everything inside it |
| `words` | Up to 100 characters. Each word must be the beginning of a word in the name or an SKU. At most 10 words count |
| `attributes` | Filters by public attributes, by their code |
| `options` | Filters by options, in the main language |
| `sort` | `place` (only with `category`), `name`, or `newest`. Without it, `place` with a category, and otherwise `newest` |

## Filters

| Kind | Example | Meaning |
|---|---|---|
| choice, choices | `material:leather,cotton` | One of them |
| yes or no | `foldable:true` | A product without a value has neither |
| number | `width:10..200`, `width:..200`, `width:10..`, `width:10` | Both ends belong to it |
| date | `made_on:2026-01-01..` | The same |
| option | `Size:M,L` | One of them |

- `;` is between two filters, and `,` between two values.
- `\` before `;`, `:`, `,` or `\` makes it a normal character: `Size:1\,5 l`.
- A request can have 10 filters with 50 values each. Encode the values for an address as usual.

## Errors

| Answer | Meaning |
|---|---|
| `404 not_found` | There is no open channel with this code |
| `422 invalid_input` | See `problems`. An `unknown` attribute may exist, but it is not for shoppers |
| `503` | The index is not ready. Try again later |
