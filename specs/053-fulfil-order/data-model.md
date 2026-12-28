# Data Model: Fulfil an order

## `fulfilment.parcel`

| Column | Rules |
|---|---|
| `id` | |
| `order_id`, `location_id` | Of `sales` and `inventory` |
| `state` | `sent`, then at most once `returned` |
| `carrier`, `tracking` | 1 to 200 characters, or null |
| `sent_at`, `returned_at` | |

## `fulfilment.parcel_line`

The pieces of a parcel: `parcel_id`, `variant_id`, `quantity` above zero.

## `fulfilment.open_order`

The IDs of confirmed orders that still hold stock.

## Change log

| Kind | Action |
|---|---|
| `fulfilment.parcel` | `sent`, `edited`, `returned` |

## Follower

`fulfilment.orders` follows `sales.order`.
