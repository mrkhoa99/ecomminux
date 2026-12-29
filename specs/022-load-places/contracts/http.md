# Contract: HTTP

It adds fields to a line of [`POST /v1/admin/catalog/sources/{source}/products`](../../019-bulk-changes/contracts/http.md). The
line must be on one line in the file:

```json
{
  "key": "A-1001",
  "categories": [["Clothes", "T-shirts"], ["New"]],
  "not_in_categories": [["Sale"]],
  "markets": {"eu": "yes", "us": "no"},
  "channels": {"eu_outlet": "default"},
  "special": [
    {"language": "fr", "name": "T-shirt en coton", "description": "Très doux"},
    {"market": "ch", "name": "Leibchen"},
    {"channel": "eu_outlet", "language": "fr", "attributes": {"care": "Laver à froid"}}
  ]
}
```

- A category is the list of names from the top of the tree. Capital letters do not count.
- Markets, channels and languages have their code.
- `special` has the fields of `PATCH /products/{id}/special-values`, without a version. Without a language, the values
  are in the main one.

| Problem | Field | Code |
|---|---|---|
| The path does not exist | `categories[0]` | `unknown` |
| An empty path | `categories[0]` | `invalid` |
| The same category twice, also in the other list | `not_in_categories[0]` | `repeated` |
| More than 100 paths or places | `categories`, `special` | `too_many` |
| A market or channel that does not exist | `markets.eu`, `special[0].market` | `unknown` |
| The same place twice | `special[1]` | `repeated` |
| Everything else in a place, as in C5 | such as `special[0].language` | as in C5 |

Problems inside `special` are named when everything else in the line is right.

The entries in the change log are those of the single requests: `products_changed` for a category, and `offers_changed` and
`values_changed` for the product.
