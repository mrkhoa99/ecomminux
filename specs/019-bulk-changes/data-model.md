# Data Model: Bulk changes

## Schema `catalog`

| Table | Columns | Rules |
|---|---|---|
| `product_key` | `source`, `key`, `product_id`, `line`, `version` | `source` and `key` together are unique. A product has at most one key in a source |

- `line` is the SHA-256 fingerprint of the last loaded line, and `version` the version of the product after it. Both only say whether a line can be passed over.
- A key stays with its product. Products are never deleted (C1).

## Which product a line means

1. The product with this key in this source.
2. Otherwise, the product that has one of the SKUs, if it is only one and has no key in this source. It gets the key.
3. Otherwise, a new product, if no SKU is in use.
4. Otherwise, the line is refused.

## What a line changes

| Field | Missing | Given |
|---|---|---|
| `name`, `type`, `state` | stays | is set |
| `description` | stays | is set. An empty text removes it |
| `attributes` | stay | those in the line are set. `null` removes one |
| `options` | stay | options and values that the product does not have are added at the end |
| `variants` | stay | found by SKU and changed, or added. The same rules count for each field inside |

A new product needs a name and at least one variant, and is a draft unless `state` is `active`.

## Limits

| Field | Rule |
|---|---|
| `source` | 1 to 40 lowercase letters, digits, `-` or `_` |
| `key` | 1 to 200 characters, without control characters. Capital letters count |
| Line | up to 1 MB |
| Product | the limits of C1, C2 and C10 |

## Changes

| Entry in the change log | Action |
|---|---|
| `catalog.product` | `created` or `edited`. Also `activated` or `made_draft`, if the state changes |
