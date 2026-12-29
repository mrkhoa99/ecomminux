# Contract: HTTP

It adds to the contracts of [C1](../../010-products/contracts/http.md), [C5](../../015-market-values/contracts/http.md) and
[F17](../../017-file-storage/contracts/http.md), and follows the same rules.

| Request | Permission | Answer |
|---|---|---|
| `POST /v1/admin/catalog/files/product_image` | `catalog.edit` | the file with its ID, as in F17. Images also have `width` and `height` |
| `PUT /v1/admin/catalog/products/{id}/images` | `catalog.edit` | `{"id": "1", "version": "4", "images": ["7", "5"]}` |
| `GET /v1/admin/catalog/products/{id}/images` | `catalog.view` | the images with the texts in all languages, to edit them |
| `GET /v1/admin/catalog/products?without_image_text_in=fr` | `catalog.view` | products with an image that has no French text. The main language is allowed too |

## Save the images

```json
{
  "version": "3",
  "images": [
    {"file": "91", "linked_to": ["12"], "text": "Red T-shirt from the front", "translations": {"fr": "T-shirt rouge, de face"}},
    {"id": "5"},
    {"id": "4", "linked_to": [], "translations": {"fr": null}}
  ]
}
```

- `images` is the complete new list, in the new order. **An image that is left out is removed.**
- `file` adds a new image, and `id` keeps one that the product has. Exactly one of them is needed.
- `linked_to` has the IDs of option values. An empty list means all variants.
- For an image with an `id`, only what is sent is changed. An empty text removes a text, and so does `null` for a translation.
- `version` is the one of the images, not of the product.

| Problem | Field | Code |
|---|---|---|
| A file that does not exist, or that somebody else has sent | `images[0].file` | `not_found` |
| An image whose size cannot be read | `images[0].file` | `unreadable` |
| The same file or image twice | `images[1].file` | `repeated` |
| An image that the product does not have | `images[0].id` | `unknown` |
| A value that the product does not have | `images[0].linked_to[1]` | `unknown` |
| More than 100 images | `images` | `too_many` |

An archived product, or an old `version`, is refused with 409.

## Read images

`GET /products/{id}` also has:

```json
{
  "images": {
    "version": "4",
    "items": [
      {"id": "7", "address": "/files/3f0c...", "type": "image/jpeg", "width": 1200, "height": 1600, "linked_to": ["12"], "text": "Red T-shirt from the front"}
    ]
  },
  "variants": [{"id": "31", "images": ["7", "5"]}]
}
```

- The `images` of a variant are IDs in the right order. The other fields of a variant are the same as before.
- `text` is `null` if there is none.

`GET /products/{id}/values?language=fr` has the same `images`, with the texts in this language, or otherwise in the main one.

Each product in `GET /products`, `GET /categories/{id}/products` and `GET /channels/{channel}/products` also has its main image,
or `null`. For a channel, its text is in the language of the request:

```json
{"id": "1", "name": "T-shirt", "image": {"address": "/files/3f0c...", "width": 1200, "height": 1600, "text": "Red T-shirt from the front"}}
```

## Changed answers of other requests

- `PATCH /products/{id}` answers 422 with the code `in_use` for `options` if it removes an option value with images. The message has their IDs.
- `DELETE /languages/{id}`, and a change of the main language, are refused while images have texts in other languages, as in C11.
