# HTTP Contract: Provider notices

## Send a notice

`POST /v1/payment/notices/{provider}`, for the company. The body and the headers are those of the company. No key of the shop, no `Visitor` and no
`Idempotency-Key` are needed, and none of them has a meaning here.

| Answer | Meaning |
|---|---|
| 200 `{}` | The shop has it. It does not say whether the shop knows the payment |
| 404 | There is no such provider, or it takes no notices |
| 413 | More than 1 MB |
| 422 `not_genuine` | It is not from the company |
| 503 | Send it again |

The test provider takes `{"reference": "test_..."}`, without a signature.
