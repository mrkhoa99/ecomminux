# Show product images

This guide shows how to add images to a product, choose which variants show them, and describe them in words. It is for
developers of clients.

You need a key with the permissions `catalog.view` and `catalog.edit`, see [Control access](control-access.md), and a
product with the option value "Red". The French text needs the language French, see
[Use special values](use-special-values.md).

**1. Send each photo.** It can be a JPEG, PNG, WebP, AVIF or GIF file of up to 20 MB. The answer has its ID:

```bash
curl -X POST http://127.0.0.1:4000/v1/catalog/files/product_image \
  -H "Authorization: Bearer $KEY" -H "File-Name: red.jpg" --data-binary @red.jpg
```

**2. Read the product.** You need the ID of "Red" in `options`, and the `version` inside `images`:

```bash
curl -H "Authorization: Bearer $KEY" http://127.0.0.1:4000/v1/catalog/products/1
```

**3. Save the images,** in the order in which to show them. The first one is the main image:

```bash
curl -X PUT http://127.0.0.1:4000/v1/catalog/products/1/images \
  -H "Authorization: Bearer $KEY" -H "Idempotency-Key: images-1" -H "Content-Type: application/json" \
  -d '{"version": "1", "images": [{"file": "1", "linked_to": ["3"], "text": "Red T-shirt from the front", "translations": {"fr": "T-shirt rouge, de face"}}]}'
```

**4. Show them.** The first request is for staff. The second one has the texts in the language of the reader:

```bash
curl -H "Authorization: Bearer $KEY" http://127.0.0.1:4000/v1/catalog/products/1
curl -H "Authorization: Bearer $KEY" "http://127.0.0.1:4000/v1/catalog/products/1/values?language=fr"
```

Each variant has a list `images` with the IDs to show, in the right order. The `address` of an image works without a key.
Lists of products have the main image.

All requests are in the [contract](../../specs/018-product-media/contracts/http.md).

## Which variants show an image

| `linked_to` | Shown for |
|---|---|
| Nothing | All variants |
| Red | Red in all sizes, also in those that are added later |
| Red, Orange | All red and all orange variants |
| Red, S | Only red in S |

A variant shows its own images first, and then those for all variants.

## Good to know

- **Always send the complete list.** An image that you leave out is removed from the product. For an image that stays, its
  `id` is enough: `{"id": "5"}` keeps its links and texts.
- **`version` is the one inside `images`,** and not the one of the product. So a new photo does not stop staff who edit the
  name.
- **Photos are public, and kept exactly as you sent them.** Many cameras and phones save the place where a photo was taken
  in it. Remove this before you send a photo that you took at home.
- **Send images that are ready for the web.** The platform does not make them smaller yet.
- **Use `width` and `height`** to keep room for the image, so that the page does not jump while it loads.
- **`text` is `null` if nobody has described the image.** Do not show the name of the file instead, because screen readers
  read it aloud. `GET /products?without_image_text_in=fr` finds products with a missing text.
- **An option value with an image cannot be removed.** Change `linked_to` first. Renaming the value is always possible.
- **Follow `catalog.product`** if you keep a copy, see [Follow changes](follow-changes.md). The action is
  `images_changed`.
