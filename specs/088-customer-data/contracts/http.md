# Contract: HTTP

## For a customer who is signed in

| Request | Meaning |
|---|---|
| `GET /v1/customer/me/data` | Everything that the shop has. It counts as 50 requests |
| `DELETE /v1/customer/me` | Deletes the account. It counts as 50 requests, and takes no `Idempotency-Key` |

The body of `DELETE` is `{"password": "...", "device": "..."}`. `device` can be left out. The answer is 200 with `null`.

| Answer | Meaning |
|---|---|
| 401 | Nobody is signed in. Also if the same request is sent a second time |
| 422 `password`: `wrong` | Nothing was deleted |
| 422 `password`: `blocked` | Too many wrong ones, as for signing in |

## For staff

| Request | Permission |
|---|---|
| `GET /v1/admin/customer/accounts/{id}/data` | `customer.export` |
| `DELETE /v1/admin/customer/accounts/{id}`, with an `Idempotency-Key` and the body `{}` | `customer.delete` |
| `GET /v1/admin/sales/orders-of-deleted-customers`, with `limit` and `after`, the oldest order first | `sales.view` |

```json
{"items": [{"order": "2", "number": "K7M-2QX-94T", "customer": "1", "ordered_at": "2026-12-28T10:00:00Z", "deleted_at": "2026-12-30T09:00:00Z"}], "next": null}
```

## The export

| Part | From | Content |
|---|---|---|
| `account`, `addresses`, `sign_ins` | `customer` | No password, and no text of a session |
| `cart_lines` | `cart` | |
| `checkout_choices` | `checkout` | |
| `orders` | `sales` | As the buyer sees them, with `payment_details` |
| `invoices_and_credit_notes` | `invoicing` | As the buyer sees them |
| `parcels` | `fulfilment` | With `order_number` |
| `downloads` | `download` | Which were started, and when |

A part is missing only if the project does not have the module.
