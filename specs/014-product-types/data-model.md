# Data Model: Product types

Schema `catalog`.

| Table | Columns | Rules |
|---|---|---|
| `product_type` | `id`, `name`, `attributes`, `options`, `delivery`, `archived`, `version` | `attributes` is a list of codes. `options` is a list of names with their values |
| `product` | new: `type_id` | Empty for existing products |

## Limits

| Field | Rule |
|---|---|
| Name | 1 to 100 characters. Not twice, also among archived types, and upper and lower case count as the same |
| Attributes | each one once, and not archived when it is added |
| Options | the same rules as for a product (C1) |
| Delivery | a delivery kind that a module offers. Without it, `shipped` |
| Types | 500 in the shop, with archived ones |

## Changes

Changes of a type are recorded as `catalog.product_type`, with the action `created`, `edited`, `archived` or `restored`.
Giving a product a type is an edit of the product.
