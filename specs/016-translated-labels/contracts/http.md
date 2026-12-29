# Contract: HTTP

It adds to the contracts of [C2](../../011-custom-attributes/contracts/http.md), [C3](../../012-categories/contracts/http.md)
and [C5](../../015-market-values/contracts/http.md), and follows the same rules.

| Request | Permission | Answer |
|---|---|---|
| `PATCH /v1/admin/catalog/categories/{id}/translations` | `catalog.manage_categories` | `{"id": "4", "version": "12"}` |
| `GET /v1/admin/catalog/categories/{id}/translations` | `catalog.view` | a page, one item for each language |
| `PATCH /v1/admin/catalog/attributes/{id}/translations` | `catalog.manage_attributes` | `{"id": "3", "version": "13"}` |
| `GET /v1/admin/catalog/attributes/{id}/translations` | `catalog.view` | a page, one item for each language |
| `PATCH /v1/admin/catalog/words` | `catalog.edit` | the words with their new versions |
| `GET /v1/admin/catalog/words?language=fr` | `catalog.view` | a page. `option` can be sent to get only its words |
| `GET /v1/admin/catalog/words/{id}` | `catalog.view` | one word, for programs that follow the change log |
| `GET /v1/admin/catalog/untranslated-labels?language=fr` | `catalog.view` | a page of labels without a French text |

These requests now also take `language`: `GET /categories`, `GET /categories/{id}`, `GET /products/{id}/categories`,
`GET /attributes` and `GET /attributes/{id}`. The names are then in this language. Without it, nothing changes.

## Translate a category or an attribute

```json
{"language": "fr", "version": "12", "name": "Chaussures", "description": ""}
```

```json
{"language": "fr", "name": "Matière", "choices": {"leather": "Cuir", "wool": null}}
```

- `version` is the one of this translation. Leave it out if there was none.
- Only what is sent is changed. An empty text or `null` takes a translation back.
- The answer has `"version": null` if nothing is left.

## Translate words

```json
{
  "language": "fr",
  "words": [
    {"option": "Colour", "text": "Couleur"},
    {"option": "Colour", "value": "Red", "text": "Rouge", "version": "31"}
  ]
}
```

- Without `value`, it is the name of the option.
- Each word has its own version. If one of them is refused, none is saved.
- The answer is `{"words": [{"id": "7", "version": "40"}, {"id": "2", "version": "41"}]}`, in the same order. Both are `null` for a word that was taken back.

## What a reader gets

`GET /products/{id}/values?channel=eu_web&language=fr` answers as before, and also with:

```json
{
  "options": [
    {"id": "11", "name": "Couleur", "values": [{"id": "12", "value": "Rouge"}, {"id": "13", "value": "Dark red"}]}
  ],
  "labels": {
    "material": {"name": "Matière", "choices": {"leather": "Cuir", "wool": "Wool"}}
  }
}
```

- `labels` has the attributes for which the product or one of its variants has a value, by code, and only the choices that are used.
- The IDs are those in `GET /products/{id}`, so a client can find the variant.

## Labels without a translation

```json
{
  "items": [
    {"kind": "category", "id": "4", "field": "description", "text": "Shoes for all"},
    {"kind": "attribute", "id": "3", "text": "Material"},
    {"kind": "choice", "id": "3", "code": "wool", "text": "Wool"},
    {"kind": "option", "option": "Size", "products": 5000},
    {"kind": "value", "option": "Colour", "value": "Dark red", "products": 1}
  ],
  "next": null
}
```

- `id` is that of the category or attribute. Its `field` is `name` or `description`.
- An empty description, archived attributes, and words of archived products are left out.
- The main language is refused with the code `invalid`, and an unknown one with `unknown`.
