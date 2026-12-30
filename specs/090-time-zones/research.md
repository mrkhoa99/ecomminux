# Research: Time zones for markets and channels

## The list of time zones is in the program

**Decision**: the library `jiff`, with its list in the program.

**Rationale**: a small container has no list. With one from the computer, two servers could show two dates. When a country changes its rules, the shop needs a new version of the library.

**Refused**: asking PostgreSQL for each time, which would add a query to each answer. The fixed-time jobs still use its list, so a name must be in both.

## Two fields and not one

**Decision**: `created_at` stays in UTC, and `created_at_local` comes next to it.

**Refused**: one field with an offset. Clients sort these times as text, which is only right in UTC.

## The local time is cut to seconds

Rounding could move a time to the next day.

## What an order and its documents keep

The columns of Magento 2.4 (`Sales/etc/db_schema.xml`) and of Medusa (`modules/order` and `modules/fulfillment`) were read on 2026-12-30. No code was taken.

| | Magento | Medusa | Here |
|---|---|---|---|
| Line of an order | SKU, name, options, description, weight, prices | SKU, title, options, description, image, prices | SKU, name, options, prices |
| Customer | Copied into the order, address in its own table | Email address and address copied | Email address and address copied |
| Invoice, credit note | SKU, name and prices copied again | No invoices in these modules | Everything copied, and the database refuses a change |
| Shipment | SKU and name copied again | SKU and title copied again | Quantity, with the name from the line of the order |

All three keep the ID of the product only to find it. A parcel needs no second copy, because a line of an order never changes.

## Checks

5 deliberate mistakes were all noticed: an order follows its channel, a document does not keep its time zone, the time zone of a channel does not count, a parcel is in UTC, and there is no
summer time.
