# Data Model: Products and variants

Schema `catalog`. All IDs are made by PostgreSQL and never used again.

| Table | Columns | Rules |
|---|---|---|
| `product` | `id`, `name`, `description`, `state`, `version` | `state` is `draft`, `active` or `archived`. `version` grows with each change |
| `product_option` | `id`, `product_id`, `place`, `name` | `place` is the order that staff chose |
| `option_value` | `id`, `option_id`, `place`, `value` | |
| `variant` | `id`, `product_id`, `sku`, `sku_key`, `barcode`, `delivery`, `archived`, `value_ids` | `sku_key` is unique in the shop. `value_ids` is unique in the product. The order is the order of the IDs |

## Limits

| Field | Rule |
|---|---|
| Name of a product | 1 to 255 characters |
| Description | up to 50,000 characters, can be empty |
| SKU | 1 to 100 characters, without control characters. Spaces around it are removed. Upper and lower case count as the same |
| Barcode | up to 100 characters. Empty means none |
| Name of an option, and a value | 1 to 100 characters. Different within the product or the option, also in lower case |
| Name of a delivery kind | 1 to 40 lowercase letters, digits or underscores |
| Options, values of each, variants | 5, 200 and 1,000. Archived variants count too |

## States

```text
create --> draft <--> active
             ^  \       |
     restore |   v      v
             +-- archived
```

- `archived` to `active` is refused: restore it first, then make it active.
- Asking for the state that it already has succeeds and changes nothing, also with an old version.
- A variant is archived or not. The last one that is not archived cannot be archived while the product is active, and a product without such a variant cannot be made active.

## May it be sold?

A variant is for sale if its product is `active`, it is not archived, and its delivery kind is known in this project.

## Changes

Each change is recorded once, as `catalog.product` with the ID of the product. The action is `created`, `edited`,
`activated`, `archived`, `restored` or `made_draft`.
