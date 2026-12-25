# Data Model: Markets and channels

Schema `catalog`.

| Table | Columns | Rules |
|---|---|---|
| `market` | `id`, `code`, `name`, `currency`, `countries`, `offers_all`, `open`, `version` | `code` is unique |
| `channel` | `id`, `market_id`, `code`, `name`, `open`, `version` | `code` is unique among channels |
| `market_product` | `market_id`, `product_id`, `offered` | One setting for each product and market |
| `channel_product` | `channel_id`, `product_id`, `offered` | One setting for each product and channel |

A product is **offered** in a channel by the first of these that exists: its row in `channel_product`, its row in
`market_product`, `offers_all` of the market. It is **for sale** if it is also active, and the channel and market are open.

## Limits

| Field | Rule |
|---|---|
| Code | 1 to 40 lowercase letters, digits or underscores |
| Name | 1 to 100 characters |
| Countries | codes of ISO 3166-1 with two letters, each one once |
| Markets and channels | 250 and 500 in the shop |
| Products in one request | 1 to 1,000, each one once |

## Changes

| Entry in the change log | Actions |
|---|---|
| `catalog.market`, `catalog.channel` | `created`, `edited` |
| `catalog.product` | `offers_changed`, for each product whose setting changed |

A change of `offers_all` or `open` can change many products, but has one entry. A reader must follow all three kinds.
