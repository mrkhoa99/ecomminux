# HTTP Contract: Filter counts

## `GET /v1/search/filters`

Needs no permission. It has the fields `channel`, `language`, `category`, `words`, `attributes` and `options` of the
[list](../../027-search-filters/contracts/http.md), with the same meaning and errors.

```http
GET /v1/search/filters?channel=eu_web&language=fr&category=5&options=Colour:Red
```

```json
{
  "products": 12,
  "attributes": [
    {"code": "material", "name": "Matière", "kind": "choice", "unit": null,
      "values": [{"value": "leather", "name": "Cuir", "products": 9}]},
    {"code": "foldable", "name": "Pliable", "kind": "yes_no", "unit": null,
      "values": [{"value": "true", "name": null, "products": 3}]},
    {"code": "width", "name": "Largeur", "kind": "number", "unit": "cm",
      "products": 12, "from": "80", "to": "240.5"}
  ],
  "options": [
    {"option": "Colour", "name": "Couleur", "more": false,
      "values": [{"value": "Red", "name": "Rouge", "products": 12}, {"value": "Blue", "name": "Bleu", "products": 4}]}
  ]
}
```

- `products` is the number of products in the list with all filters.
- **The numbers beside a value** say how many products the list would have if only this value was chosen for its attribute or option, and all
  other filters stayed. Here, 4 products are blue, although red is chosen.
- Use `code` with `value`, and `option` with `value`, in a filter. Put `\` before `;`, `:`, `,` and `\`. `name` is only to be shown.
- An attribute has either `values`, or `from` and `to`. Those are also without its own filter.
- Choices are in the order of staff. `true` comes before `false`. Values of options come with the most common first.
- An option has at most 100 values. `more` says that there are others. There are at most 50 options.
- What no product has is not there.
