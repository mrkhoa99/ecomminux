# HTTP contract: Channels by their code

`{channel}` is the code, such as `fr`, in all of these addresses:

| Module | Addresses |
|---|---|
| `cart` | `/channels/{channel}`, `/channels/{channel}/lines`, `/channels/{channel}/lines/{variant}` |
| `checkout` | `/channels/{channel}`, and below it `address`, `codes`, `shipping_method` |
| `payment` | `/channels/{channel}` |
| `pricing` | `/channels/{channel}/prices` |
| `sales` | `/channels/{channel}/orders` |
| `catalog`, for staff | `/channels/{channel}`, `/channels/{channel}/products` |

In JSON and as a parameter, `channel` is the code too: offers, special values, a trial email, a new password, and the product search. Only the search can leave it out, and then `default` counts.

An unknown or closed channel gives 404.

## New: `GET /v1/catalog/open-channels/{channel}`

Needs no key.

```json
{"code": "fr", "name": "France", "currency": "EUR", "languages": [{"code": "fr", "main": true}, {"code": "en", "main": false}]}
```

## Changed: `PATCH /v1/admin/catalog/markets/{id}`

- `currency`: 422 `in_use` if there is already a price, a promotion, a shipping method or an order.
- `rest`: `true` for all countries that no other market has. 422 if another market has it.
