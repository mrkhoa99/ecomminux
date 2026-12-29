# HTTP Contract: Place an order

The general rules are in the [HTTP API rules](../../008-http-api-rules/spec.md).

## Order the cart

`POST /v1/sales/channels/eu_web/orders`, for everybody. Guests need the header `Visitor`, and every request needs a retry key.

```json
{
  "total": {"amount": "31.99", "currency": "EUR"},
  "email": "ada@example.com",
  "name": "Ada Example",
  "company": null,
  "street": "1 Long Road",
  "city": "Paris",
  "region": null,
  "phone": null,
  "payment": {"provider": "test", "token": "approve"}
}
```

The country and the postcode are those chosen in the checkout. `payment` is not needed if the total is zero.

```json
{"id": "12", "number": "K7M-2QX-94T"}
```

| Error | When |
|---|---|
| 422 `cart`: `no_lines`, `lines`, `address`, `postcode`, `no_shipping`, `shipping_method`, `tax` | The totals say that this is missing |
| 422 `total`: `changed` | The message has the new total |
| 422 `payment`: `required` | The total is not zero |
| 422 `payment.provider`, `payment.token` | As in [payments](../../044-payment-providers/contracts/modules.md) |
| 422 `email`, `name`, `company`, `street`, `city`, `region`, `phone`: `invalid`, `required` | Too long, or with control characters. Empty although it is needed |
| 422 `lines[0].quantity`: `not_enough` | The goods are gone. The number is the place in the cart |
| 422 `codes`: `stopped`, `used_up`, `not_running` | A code was used up in this moment |
| 409 | The cart has changed since the total was calculated. Look at it again |
| 503 | A company for shipping or tax does not answer. Nothing is saved |

## Read an order as the buyer

`GET /v1/sales/my-orders/K7M-2QX-94T`. Small letters and missing hyphens are fine. 404 if it belongs to somebody else.

## Read orders as staff

`GET /v1/admin/sales/orders/12` and `GET /v1/admin/sales/orders`, with `sales.view`. The list has `limit` and `after`, the newest first.

```json
{
  "id": "12", "number": "K7M-2QX-94T", "state": "pending", "channel": "eu_web", "market": "1",
  "lines": [{
    "variant": "5", "product": "3", "sku": "SHIRT-M", "name": "Shirt", "options": {"Size": "M"}, "quantity": 2,
    "total": {"amount": "30.00", "currency": "EUR"}, "discount": {"amount": "3.00", "currency": "EUR"}, "tax": {"amount": "4.50", "currency": "EUR"}
  }],
  "goods": {}, "discount": {}, "shipping": {}, "tax": {}, "total": {}, "prices_include_tax": true,
  "discounts": [], "taxes": [],
  "shipping_method": "standard", "shipping_name": "By standard",
  "address": {"name": "Ada Example", "company": null, "street": "1 Long Road", "city": "Paris", "region": null, "postcode": "75001", "country": "FR", "phone": null},
  "email": "ada@example.com",
  "payment": "7",
  "created_at": "2026-12-28T10:00:00Z"
}
```

All amounts look like those of the lines. Entries of the list have no `lines`, `discounts`, `taxes`, `address`, `shipping_method` and `shipping_name`.
