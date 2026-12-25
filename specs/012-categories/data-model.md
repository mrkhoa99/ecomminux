# Data Model: Categories

Schema `catalog`.

| Table | Columns | Rules |
|---|---|---|
| `category` | `id`, `parent_id`, `place`, `name`, `description`, `visible`, `version` | `parent_id` is empty at the top. A parent cannot be deleted |
| `category_product` | `category_id`, `product_id`, `place` | Each product once in a category. Each place once in a category |

Deleting a category also deletes its rows in `category_product`. Products are never deleted.

## Limits

| Field | Rule |
|---|---|
| Name | 1 to 200 characters. Not twice under the same parent, and upper and lower case count as the same |
| Description | up to 10,000 characters |
| Categories | 5,000 in the shop |
| Levels | 10. A category at the top is on level 1 |
| Products in one request | 1,000, each one once |

## Changes

| Entry in the change log | Actions |
|---|---|
| `catalog.category` | `created`, `edited`, `moved`, `deleted` |
| `catalog.category` | `products_changed`: products were added, placed or removed |

The entry names the category, not each product. A reader such as the product index (X1) reads the products of that
category again.
