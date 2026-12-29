# HTTP Contract: Capture and refund

## Refund

`POST /v1/admin/payment/payments/{payment}/refunds`, with `payment.refund`:

```json
{"amount": {"amount": "10.00", "currency": "EUR"}, "note": "One shirt came back"}
```

`note` is optional. For a payment without a company, `reference` says where to find the money that went back, and is optional too. The answer is `{"id": "3"}`. The provider is
asked a moment later.

| Problem | Status |
|---|---|
| More than what is left | 422 `amount` `too_much`, with the amount that is left |
| Zero or less | 422 `amount` `invalid` |
| Another currency | 422 `amount` `wrong_currency` |
| `reference`, but a company gives the money back | 422 `reference` `not_used` |
| Another move of this payment has the reference | 422 `reference` `taken` |
| Nothing was taken yet, or the provider cannot refund | 409 |

## Take money that is held

`POST /v1/admin/payment/payments/{payment}/capture`, with `payment.capture`, and an `amount` as above. The answer is `{"id": "2"}`.

| Problem | Status |
|---|---|
| More than what is held | 422 `amount` `too_much` |
| The money is not held, or is taken already | 409 |

## See the money

`GET /v1/admin/payment/payments/{payment}/money`, with `payment.view`:

```json
{
  "held": {"amount": "0.00", "currency": "EUR"},
  "taken": {"amount": "30.00", "currency": "EUR"},
  "refunding": {"amount": "5.00", "currency": "EUR"},
  "refunded": {"amount": "10.00", "currency": "EUR"},
  "refundable": {"amount": "15.00", "currency": "EUR"},
  "moves": [{"id": "3", "kind": "refund", "amount": {"amount": "10.00", "currency": "EUR"}, "state": "done", "reference": "...", "note": null,
             "created_at": "...", "changed_at": "..."}]
}
```

`held` can still be taken. The newest move is first.
