# Data Model: Invoices and credit notes

## `invoicing.seller`

One row for each market: `market_id`, `version`, `details` (name, address, tax number), `invoice_prefix`, `credit_prefix`.

## `invoicing.series`

| Column | Rules |
|---|---|
| `prefix` | Does not end with a digit |
| `tax_number` | Of the only company that may use it. It can change while there is no number |
| `last` | The last number, from 0 |

## `invoicing.document`

| Column | Rules |
|---|---|
| `id` | |
| `kind` | `invoice` or `credit_note` |
| `prefix`, `place` | Together the number. Unique |
| `order_id` | Of `sales`. One invoice for each |
| `invoice_id` | Only for a credit note |
| `refund_id` | Of `payment`, unique. Null for an invoice, and for the rest of a cancelled order |
| `market_id`, `issued_at` | |
| `content` | Everything that it shows |

Triggers refuse every change.

## `invoicing.waiting`

Confirmed orders whose market has no seller.

## Change log

| Kind | Action |
|---|---|
| `invoicing.document` | `created` |
| `invoicing.seller` | `created`, `edited`. The ID is the one of the market |

## Follower and job

`invoicing.orders` follows `sales.order` and `payment.refund`. The job `invoicing.write_waiting` runs after a seller is set.
