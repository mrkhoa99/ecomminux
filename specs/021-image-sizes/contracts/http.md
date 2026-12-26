# Contract: HTTP

It adds to the contract of [C6](../../018-product-media/contracts/http.md). No request changes.

Every image in an answer also has `copies`. These are the `images` of `GET /products/{id}`, `GET /products/{id}/images` and
`GET /products/{id}/values`, and the main `image` in all lists of products:

```json
{
  "address": "/files/3f0c...",
  "width": 3000,
  "height": 4000,
  "copies": [
    {"address": "/files/91ab...", "width": 320, "height": 427},
    {"address": "/files/77c2...", "width": 640, "height": 853},
    {"address": "/files/0e5d...", "width": 1280, "height": 1707},
    {"address": "/files/c419...", "width": 1920, "height": 2560}
  ]
}
```

- From small to large. All are WebP images.
- **The list is empty** until the copies are ready, and for images without copies: AVIF, moving images, damaged ones, and very large ones. A usual JPEG photo can have 96
  megapixels, and every image can have 30. Use `address` then.
- `address` is the original, as before.
- The addresses are public and never get another content, like those of all public files (F17).

When the copies are ready, the change log has `catalog.product` with the action `image_copies_made`. The `version` of the
images stays the same.
