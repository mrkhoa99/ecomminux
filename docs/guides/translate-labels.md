# Translate labels

**Labels** are the texts around a product: names of categories, attributes and their choices, options such as "Size", and
their values such as "Red". This guide shows how to translate them. It is for developers of clients. To translate the
product itself, see [Use special values](use-special-values.md).

You need a key with the permissions `catalog.view`, `catalog.edit`, `catalog.manage_attributes` and
`catalog.manage_categories`, see [Control access](control-access.md). The shop needs a main language and French, see
[Use special values](use-special-values.md).

**1. See what has no French text yet:**

```bash
curl -H "Authorization: Bearer $KEY" "http://127.0.0.1:4000/v1/admin/catalog/untranslated-labels?language=fr"
```

**2. Translate a category, and an attribute with its choices.** The IDs are in the list:

```bash
curl -X PATCH http://127.0.0.1:4000/v1/admin/catalog/categories/1/translations \
  -H "Authorization: Bearer $KEY" -H "Idempotency-Key: shoes-fr" -H "Content-Type: application/json" \
  -d '{"language": "fr", "name": "Chaussures"}'

curl -X PATCH http://127.0.0.1:4000/v1/admin/catalog/attributes/1/translations \
  -H "Authorization: Bearer $KEY" -H "Idempotency-Key: material-fr" -H "Content-Type: application/json" \
  -d '{"language": "fr", "name": "Matière", "choices": {"leather": "Cuir"}}'
```

**3. Translate the words of options once, for all products:**

```bash
curl -X PATCH http://127.0.0.1:4000/v1/admin/catalog/words \
  -H "Authorization: Bearer $KEY" -H "Idempotency-Key: words-fr-1" -H "Content-Type: application/json" \
  -d '{"language": "fr", "words": [{"option": "Colour", "text": "Couleur"}, {"option": "Colour", "value": "Red", "text": "Rouge"}]}'
```

**4. Read them.** A product gives everything for its page in one answer:

```bash
curl -H "Authorization: Bearer $KEY" "http://127.0.0.1:4000/v1/admin/catalog/products/1/values?language=fr"
curl -H "Authorization: Bearer $KEY" "http://127.0.0.1:4000/v1/admin/catalog/categories?language=fr"
```

All requests are in the [contract](../../specs/016-translated-labels/contracts/http.md).

## Good to know

- **A label without a translation is shown in the main language.** An empty text takes a translation back.
- **Upper and lower case do not matter in words.** "Red" and "RED" are the same word, but "Dark red" is another one. If
  staff rename a value, it needs a translation again.
- **A value belongs to its option.** "Light" can be "Clair" for a colour and "Léger" for a weight.
- **Send `version` to change a translation that exists.** Each one has its own, so a translator does not stop staff who
  edit the category or attribute.
- **Up to 500 words fit in one request.** Either all are saved or none.
- **Use IDs and codes in programs**, and not the names, because names depend on the language.
- **Read the list of missing labels sometimes, and not for each page of a shopper.** In a very large shop, it takes more
  than half a second.
- **Follow `catalog.category`, `catalog.attribute` and `catalog.word`** if you keep a copy, see
  [Follow changes](follow-changes.md). The action is `translated`. A word can also be `removed`.
