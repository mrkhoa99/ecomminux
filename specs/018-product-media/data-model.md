# Data Model: Product media

## Schema `kernel`

| Table | New columns | Rules |
|---|---|---|
| `file` | `width`, `height` | Both or none. More than 0. Only for images whose size could be read. As a shopper sees the image |

## Schema `catalog`

| Table | Columns | Rules |
|---|---|---|
| `product` | new: `images_version` | Starts with 1, and goes up with each change of the images |
| `product_image` | `id`, `product_id`, `place`, `file_id`, `text` | A place and a file are only once in a product. `text` is in the main language, or `NULL` |
| `image_link` | `image_id`, `value_id` | Each pair only once. A value with a link cannot be deleted. Deleted with its image |
| `image_text` | `image_id`, `language_id`, `text` | One for each language, never the main one. Deleted with its image |

- `file_id` is the ID of a file of the kind `catalog.product_image`. The catalog tells the kernel when it starts and stops using a file.
- `place` has no gaps and starts with 0. The image with the place 0 is the main image.

## Which images a variant gets

1. The images with links, if the variant has one of the linked values for each option that the links name.
2. The images without links.

Both are in the order of `place`.

## Limits

| Field | Rule |
|---|---|
| Images of a product | up to 100 |
| File | JPEG, PNG, WebP, AVIF or GIF, up to 20 MB, with a size that can be read |
| Links of an image | values of its own product, each only once |
| Text | 1 to 500 characters. An empty text removes it |

## Changes

| Entry in the change log | Action |
|---|---|
| `catalog.product` | `images_changed`. The version of the product stays the same |
