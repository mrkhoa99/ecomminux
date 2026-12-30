# Contract: HTTP

Every order has two more fields, alone and in lists:

```json
{ "guest": 0, "customer": "12" }
```

For a guest: `{ "guest": 1, "customer": null }`.

`GET /v1/admin/sales/orders?guest=1` lists only orders of guests, `?guest=0` only those of customers. Another value gives a 422 for `guest`.
