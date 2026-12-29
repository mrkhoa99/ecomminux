# HTTP Contract: Price calculation

## For staff

`GET /v1/admin/pricing/markets/{market}/variants/{variant}/price?quantity=10`

New in the [answer](../../032-price-lists/contracts/http.md) are `total` and `reasons`:

```json
{
  "price": {"amount": "8.00", "currency": "EUR"},
  "total": {"amount": "80.00", "currency": "EUR"},
  "list": "3",
  "former": null,
  "reasons": [
    {"kind": "base_price", "price": {"amount": "9.00", "currency": "EUR"}},
    {"kind": "price_list", "list": "3", "quantity": 10, "price": {"amount": "7.99", "currency": "EUR"}},
    {"kind": "rule", "code": "swiss.five_cents", "price": {"amount": "8.00", "currency": "EUR"}}
  ]
}
```

- Each reason has the price after it. The last one is `price`.
- Without a price, `total` is `null` and `reasons` is empty.
- 422 `quantity`: `too_large`, if the total does not fit.

## For shoppers

`GET /v1/pricing/channels/{channel}/prices?variants=11,12&quantity=1`

Nobody has to sign in.

```json
{"prices": [
  {"variant": "11", "price": {"amount": "7.00", "currency": "EUR"}, "total": {"amount": "7.00", "currency": "EUR"}, "former": {"amount": "9.00", "currency": "EUR"}},
  {"variant": "12", "price": null, "total": null, "former": null}
]}
```

- In the order of `variants`, which has 1 to 100 different IDs with commas between them. Without `quantity`, it is 1.
- `price` is `null` if the variant has no price, is not for sale in this channel or does not exist. Nobody can buy it.
- A closed or unknown channel is 404.

| Error | When |
|---|---|
| 422 `variants`: `required`, `invalid`, `too_many`, `repeated` | None, not IDs, more than 100, or one twice |
| 422 `quantity`: `invalid`, `too_large` | Zero, or the total does not fit |
