# Research: Guest flag of an order

## The database works the values out

**Decision**: `guest` and `customer_id` are generated columns. They come from `owner`, which every order has.

**Rationale**: old orders are right at once, and no code can save a flag that does not fit.

**Cost**: PostgreSQL writes the table again during the update, and locks it for this time.

**Refused**: a usual column that `PlaceOrder` sets. It needs a second step for old orders, and can be wrong.

## 0 and 1

**Decision**: the maintainer asked for 0 and 1. It is a number in the database, the API and the filter. Other flags stay `true` and `false`; the guide says so.

## The buyer sees both, too

**Decision**: an own order has the same fields. A customer already reads the own number with `GET /v1/customer/me`.

## Checks

- Orders that were saved before the change have the right values after it.
- 4 deliberate mistakes were all noticed: the values of the flag are swapped, the filter is ignored, a 2 is accepted, and the customer is missing.
