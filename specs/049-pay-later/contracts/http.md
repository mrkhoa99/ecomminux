# HTTP Contract: Pay later

The general rules are in the [HTTP API rules](../../008-http-api-rules/spec.md).

## Offer it

`PUT /v1/admin/payment/markets/1`, with `payment.edit`. Two providers are always there: `cash_on_delivery` and `bank_transfer`.

```json
{"methods": [
  {"provider": "cash_on_delivery", "name": "Pay at the door", "instructions": "Please have the exact amount ready."},
  {"provider": "bank_transfer", "name": "Bank transfer", "instructions": "IBAN FR00 1234\nExample Shop", "days": 10}
]}
```

| Problem | Code |
|---|---|
| A transfer without `instructions` | `methods[1].instructions` `required` |
| `instructions` for a provider that takes the money itself | `methods[0].instructions` `not_used` |
| `days` outside of 1 to 90 | `methods[1].days` `out_of_range` |
| `days` without a transfer | `methods[0].days` `not_used` |

`GET /v1/payment/channels/eu_web` has `later` for each method: `on_delivery`, `transfer` or null. With a value, no token is needed. It does not have the
instructions.

## Order

`POST /v1/sales/channels/eu_web/orders` with `"payment": {"provider": "cash_on_delivery"}`. 422 `payment.provider` `not_shipped` if anything in the cart is not
shipped, and `payment.token` `required` if another provider needs a token.

`GET /v1/sales/my-orders/{number}` and `POST /v1/sales/my-orders/{number}/payment` have `to_pay` for the buyer, or null:

```json
{"later": "transfer", "amount": {"amount": "35.00", "currency": "EUR"}, "instructions": "IBAN FR00 1234", "until": "2027-01-07T10:00:00Z"}
```

After the end of the time, the order is `cancelled`, and the reason of the payment is `not_paid`.

## The money is there

`POST /v1/admin/payment/payments/7/receive`, with `payment.receive`:

```json
{"amount": {"amount": "35.00", "currency": "EUR"}, "reference": "2027-01-03 No. 118"}
```

`reference` is optional: where to find it in the account or the cash book. It must be another one for each payment of a provider.

| Problem | Status |
|---|---|
| Another amount | 422 `amount` `wrong` |
| The reference is used already | 422 `reference` `taken` |
| It is received already, it is too late, or a company takes this payment | 409 |

## Orders that wait for money

`GET /v1/admin/sales/unpaid-orders`, with `sales.view`. The oldest payment first, and each order has `payment_now`.
