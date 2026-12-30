# Research: Clean old orders of deleted customers

## Remove the data, not the order

**Decision**: the order stays, without the person. So reports and sums stay right, and invoices and parcels still have their order.

**Refused**: deleting the order.

## The facts of the calculation go too

They have the postcode, and the tax can depend on it. Without the postcode, the shop would calculate something else and report a difference. So a cleaned order cannot be calculated again. All its amounts stay.

## Empty text in the required columns

Name, street, city and email are required columns, so they become empty. A null would need another type in every module that reads orders. `cleaned_at` in the list says why.

## The number of the preview

Nobody can undo the cleaning, so staff must have seen what they do. A question "are you sure" can be clicked without reading. The number cannot be sent without the preview, and it also notices orders that came in between.

## Who still needs an address

**Decision**: a place where modules name the orders, as for the export of customers. `sales` does not know `fulfilment` and `invoicing`.

`sales` itself keeps pending orders, and those that were finished less than one day ago. Other modules follow the change log, so they hear a moment later that an order is confirmed.

## A credit note after the cleaning

Until now, a credit note took the buyer from the order. After the cleaning, the name would be empty. Now it takes the buyer from the invoice. For all other orders, nothing changes, because an order never changes its address.

## Checks

9 deliberate mistakes were all noticed: the postcode stays, the facts stay, pending orders are cleaned, no day of waiting, the number is not compared, an order without its invoice is cleaned, the credit note has the buyer of the order, no lock for two staff, and a viewer may clean.
