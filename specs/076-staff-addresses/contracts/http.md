# HTTP contract: Addresses for staff

| Before | Now |
|---|---|
| `POST /v1/catalog/products` | `POST /v1/admin/catalog/products` |
| `GET /v1/sales/orders` | `GET /v1/admin/sales/orders` |
| `POST /v1/promotion/promotions/{id}/coupons` | `POST /v1/admin/promotion/promotions/{id}/coupons` |
| `POST /v1/catalog/files/product_image` | `POST /v1/admin/catalog/files/product_image` |

These stay, because they need no permission:

- `/v1/search/...`, `/v1/cart/...`, `/v1/checkout/...`
- `/v1/customer/me`, `/accounts` (to register), `/sessions`, `/password`, `/password-resets` and `/addresses`
- `/v1/sales/channels/{channel}/orders` and `/v1/sales/my-orders/...`
- the messages of payment companies below `/v1/payment`
- `/v1/catalog/open-channels/{channel}`, `/v1/kernel/visitors` and `/files/...`

The whole list is in `tests/start/public_requests.txt`.

An old address answers 404 `not_found`. The contracts of the older specs have the new addresses too.
