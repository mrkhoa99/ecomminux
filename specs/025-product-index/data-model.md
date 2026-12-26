# Data Model: Product index

All tables have the column `slot` (0 or 1) and a partition for each, see [Keep an index](../../docs/guides/keep-an-index.md).

## Table `search.product`

One row for each product, channel and language.

| Column | Rule |
|---|---|
| `product_id`, `channel_id` | IDs of the catalog |
| `language` | its code, or an empty text if the shop has no languages |
| `name` | the one that counts here |
| `attributes` | the public ones that count here, by their code |

## Table `search.variant`

One row for each variant for sale: `id`, `product_id`, `sku`, `options` such as `{"Size": "M"}`, and `attributes`.

## Table `search.product_category`

One row for each category in which shoppers find the product.

| Column | Rule |
|---|---|
| `product_id`, `category_id` | IDs of the catalog |
| `place` | the order that staff chose. Empty if the product is only in a category inside this one |
