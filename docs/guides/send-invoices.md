# Invoices and credit notes

This guide is for staff who look after invoices, and for people who build a storefront or a module. The shop writes invoices and credit notes by itself.

**In the [admin](run-the-admin.md)**, the page of an order shows its invoices and credit notes. Open one to print it, or to save it as a PDF from the browser.

## Set your company

Until then, buyers can order, but their orders wait for an invoice. In the admin, the page of a market has "Enter the seller". With the API, the key needs `invoicing.edit`:

```bash
curl -X PUT http://127.0.0.1:4000/v1/admin/invoicing/markets/2/seller \
  -H "Authorization: Bearer $KEY" -H "Idempotency-Key: seller-1" -H "Content-Type: application/json" \
  -d '{"name": "Shirts Ltd", "street": "2 Port Street", "city": "Lyon", "postcode": "69001", "country": "FR",
       "tax_number": "FR12345678901", "invoice_prefix": "INV-", "credit_prefix": "CN-"}'
```

A moment later, **every confirmed order of this market without an invoice gets one**, also old ones. If another system has numbered them already, talk to your accountant first.

- The numbers are `INV-1`, `INV-2` and so on. They always begin with 1, so do not use a prefix from another system again.
- A prefix does not end with a digit. For a new year, take a new prefix, such as `2027-`.
- Markets of one company can have the same prefix, and then share its numbers. A company with another tax number needs its own.
- For a later change, read the seller with `GET`, and send its `version` too. Old documents keep the old seller.

## When a document comes

| What happens | Document |
|---|---|
| An order is confirmed | An invoice for the whole order, also if the buyer pays at the door |
| A refund is done | A credit note for this amount |
| An order with an invoice is cancelled | A credit note for everything that is left |
| An order is cancelled before it has an invoice | None |

A document never changes, and nobody can delete it. To correct an invoice, [refund](refund-a-payment.md) a part or [cancel the order](cancel-an-order.md).

**If you take only a part of held money by hand**, the invoice still has the whole total. Tell your accountant.

The date of a document is `issued_at_local`, in the time zone of its market when it was written. Set the time zone of the market first, see [Show times](show-times.md).

## Read them

```bash
curl -H "Authorization: Bearer $KEY" http://127.0.0.1:4000/v1/admin/invoicing/documents            # all, the newest first
curl -H "Authorization: Bearer $KEY" http://127.0.0.1:4000/v1/admin/invoicing/orders/12/documents  # of one order
curl -H "Authorization: Bearer $KEY" http://127.0.0.1:4000/v1/admin/invoicing/waiting-orders       # without an invoice yet
```

The key needs `invoicing.view`. The last list is empty if every market has a seller.

## For a storefront

A guest reads the documents of an own order:

```bash
curl -H "Visitor: $GUEST" http://127.0.0.1:4000/v1/invoicing/my-orders/K7M-2QX-94T/documents
```

- The answer is data, and the storefront shows it. There are no PDF files yet.
- Right after an order, the list can be empty. Ask again after some seconds.
- `taxes` has the net, the tax and the gross of each rate. `prices_include_tax` says whether the amounts of the `lines` have their tax inside.
- A credit note has amounts above zero, and no lines. `invoice` is the number that it takes back.
- Buyers see the number, so they can guess how many orders the shop has. Tax offices want it like this.

## For modules

Follow `invoicing.document` in the [change log](follow-changes.md). Each document comes once, as `created`.
