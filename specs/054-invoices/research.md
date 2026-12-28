# Research: Invoices and credit notes

## Numbers without gaps

**Decision**: a row for each prefix has the last number. The transaction that writes a document counts it up.

**Rationale**: if the transaction fails, the number goes back too.

**Refused**: a sequence of PostgreSQL. It never gives a number back, so each failed attempt leaves a gap.

## One writer at a time

**Decision**: whoever writes documents or sets a seller locks the table `series` against other writers. Readers do not wait.

**Rationale**: documents of one prefix must wait for each other anyway. With one lock, there is no deadlock, no order that waits for a seller who was set at the same moment, and
later numbers have later times. Buyers never wait, because a worker writes the documents.

**Refused**: a lock for each market and one for each prefix. It is faster only for shops with many prefixes, and needs a fixed order of locks.

## Compare, and do not count events

**Decision**: each change only says "look at this order". The command reads the order, its refunds and its documents, and writes what is missing.

**Rationale**: repeated changes, a rebuild and events in another order give the same sums.

## Never changes

**Decision**: triggers refuse `UPDATE`, `DELETE` and `TRUNCATE`. Everything that a document shows is a copy in it.

**Rationale**: a rule only in the code does not stop a mistake in a later migration. An administrator of the database can still remove the trigger, but not by accident.

## The tax of a credit note

**Decision**: the amount is split over what is left of each rate, and there over net and tax, both with `split_by`.

**Rationale**: no part is ever more than what is left, and the last credit note takes exactly the rest. So everything adds up without a correction.

**Refused**: calculating the tax from the rate each time. Several rounded credit notes would then differ from the invoice by some cents.

## When the invoice comes

**Decision**: when the order is confirmed.

**Rationale**: it is the one moment that every order has once. A payment at the door has no money before, and the goods need the invoice with them.

## Results

On a MacBook, with PostgreSQL in Docker:

- With a million old documents, the shop writes 483 invoices of 20 lines in a second. The goal is 100.
- 300 random orders of 3 people, with refunds and cancellations, while one of 25 documents could not be saved: 290 invoices and 278 credit notes without a gap, although 18
  attempts failed. The sums of each tax rate fit the money.
- 20 workers that do the same job at once write each document once, and none of them fails.

24 deliberate breaks: 20 were noticed at first, and 3 more after new tests. The last one, an invoice for a pending order, changes nothing, because no change of a pending order
reaches this code.
