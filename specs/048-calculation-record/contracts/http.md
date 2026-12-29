# HTTP Contract: Calculation record

The general rules are in the [HTTP API rules](../../008-http-api-rules/spec.md).

## Calculate an order again

`GET /v1/admin/sales/orders/12/calculation`, with `sales.view`.

```json
{
  "same": true,
  "differences": [],
  "result": {
    "lines": [{"total": {"amount": "30.00", "currency": "EUR"}, "discount": {"amount": "3.00", "currency": "EUR"}, "tax": {"amount": "4.50", "currency": "EUR"}}],
    "discounts": [{"name": "Winter", "amount": {"amount": "3.00", "currency": "EUR"}}],
    "goods": {}, "discount": {}, "shipping": {}, "tax": {}, "total": {}, "prices_include_tax": true, "taxes": []
  },
  "record": {"version": 1}
}
```

- `differences` has the names of the parts of the result that are not as in the order. It is empty if all are the same.
- `record` has the facts. Its form is for people, and can have more fields later.
- 404 `calculation` if the order is from before this version.
