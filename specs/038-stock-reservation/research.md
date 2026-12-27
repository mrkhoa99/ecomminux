# Research: Stock reservation

## 1. A number next to the level

**Decision**: a level has `quantity` and `reserved`. The rows of the orders are in `reservation`, and their sum is `reserved`. Whoever changes one of them holds the lock of the level.

**Rationale**: what is available is known without adding up all open orders. The sum lets the tests find mistakes.

## 2. Counts can go below the reserved pieces

**Decision**: no `CHECK (reserved <= quantity)`. Reserving locks the levels, and looks at what is free.

**Rationale**: if the shelf has 3 pieces and 5 are reserved, the shop has a problem that no program can refuse. With the check, staff could not save the truth, and a file at night would fail for this line. Overselling is still impossible, because a reservation never takes more than is free.

**Refused**: one conditional `UPDATE` for each variant, as the architecture planned at first. It cannot choose between locations, and a lock is needed for this anyway.

## 3. The version of a level

**Decision**: a reservation does not change the version. A parcel does.

**Rationale**: the version protects a count of the shelf. An order does not change the shelf. Otherwise nobody could count a popular variant.

## 4. One order of locks

**Decision**: all levels that the order could use are locked at once, by variant and then by location, as in I1.

**Rationale**: two commands never wait for each other in a circle. Orders for the same variant wait in turn, which is needed for the last piece anyway.

## 5. One parcel first

**Decision**: the first location with the whole order, then the first one with all pieces of a variant, then a split.

**Rationale**: a second parcel costs more than anything else here. The rule is simple enough to explain to staff.

**Refused**: finding the smallest number of parcels. It is slow with many locations, and nobody can check it by hand.

## 6. Results

Measured on a MacBook, with a PostgreSQL that may use two processor cores:

| What | Goal | Result |
|---|---|---|
| An order with 100 variants, 10 locations and 1,000,000 levels, 99 of 100 cases | 50 ms | 34.9 ms (middle: 11.1 ms) |
| 2,000 orders of the same variant from 20 callers | - | 3.2 s, about 630 in a second |

Orders of the same variant wait in turn, because each must see what the one before it has left.
