# Research: Delete and export the data of a customer

## What stays

**Decision**: the maintainer decided on 2026-12-30 that orders, invoices, shipments and credit notes keep the customer info for ever, and that a table has the orders of deleted
customers, so that they can be cleaned later.

The cleaning itself is not part of this spec. It is U6 on the map. Invoices need a decision there, because the database refuses every change of them (spec 054).

**The table has the date of the order**, so that somebody can ask for "older than 10 years".

**Risk that was told to the maintainer**: laws such as the GDPR can ask to delete personal data in old orders when there is no reason to keep it any more. The guide says so.

## A request that is running

**Problem**: a request of the customer that has begun does not see the deletion. It could save an order that is missing in the list, or a cart that nobody ever deletes.

**Decision**: the check of the session, which runs in each command of a customer, takes a shared lock for the number of the customer. The deletion takes the exclusive one first. So
it waits for what is running, and what comes later finds no session.

**Rationale**: these locks of PostgreSQL are only in memory. Commands of a customer do not wait for each other. It costs one short statement for each of them.

**Refused**:

- *A lock on the row of the session*: two sign-outs at the same time would block each other.
- *Only in the order*: each new module would have to think of it.

## Hooks and not the change log

**Decision**: two places, `customer.delete_data` and `customer.export_data`. A follower of the change log would be later than the deletion, so the list of orders could be missing.

## The password

**Decision**: a customer needs it again, so a stolen session cannot delete an account. The check is that of the sign-in, with the same limits.

The export needs only the session. It is one request with a high cost for the limit of the sender.

## The group of a customer

**Decision**: it is not in the export, because the rule of spec 059 says never to tell it to the customer. A shop that must tell it can read it in the list of customers.

## Large exports

The answer is made in memory. It is meant for people. A company with very many orders gets a large answer, and it can take several seconds.

## Checks

- After a deletion, a test searches every table of the database.
- 6 deliberate mistakes were all noticed: the deletion does not wait, the password is not checked, orders are not listed, the cart stays, the devices of everybody go, and the
  export has the orders of everybody.
