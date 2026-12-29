# HTTP Contract: Invoices and credit notes

## Seller

`PUT /v1/admin/invoicing/markets/{market}/seller`, with `invoicing.edit`:

```json
{"version": "1", "name": "Shirts Ltd", "street": "1 Long Road", "city": "Paris", "postcode": "75001", "country": "FR",
 "tax_number": "FR12345678901", "invoice_prefix": "INV-", "credit_prefix": "CN-"}
```

Without `version` for the first time. The answer is `{"version": "2"}`. `GET` gives the same fields, with `invoicing.view`.

| Problem | Status |
|---|---|
| A field is missing, or longer than 200 characters | 422 `invalid` |
| A prefix that ends with a digit, or has more than 20 characters | 422 `invoice_prefix` `invalid` |
| Another tax number uses this prefix | 422 `invoice_prefix` `taken` |
| Somebody else has changed it | 409 |

## Documents

- `GET /v1/admin/invoicing/documents`, with `invoicing.view`: all, the newest first.
- `GET /v1/admin/invoicing/orders/{order}/documents`, with `invoicing.view`: those of an order, the invoice first.
- `GET /v1/invoicing/my-orders/{number}/documents` for the buyer: the same without the IDs of the shop.
- `GET /v1/admin/invoicing/waiting-orders`, with `invoicing.view`: confirmed orders without an invoice because their market has no seller, the oldest first.

A document has `kind`, `number`, `invoice` (for a credit note, the number of its invoice), `issued_at`, `order_number`, `seller`, `buyer`, `prices_include_tax`, `lines`, `goods`,
`discount`, `shipping`, `shipping_name`, `taxes` (`percent`, `net`, `tax` and `gross` of each rate), `net`, `tax` and `total`. A credit note has amounts above zero, and no lines.
