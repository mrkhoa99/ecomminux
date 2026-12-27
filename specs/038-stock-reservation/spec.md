# Feature Specification: Stock reservation

**Feature Branch**: `038-stock-reservation`

**Created**: 2026-12-27

**Status**: Written without separate approval. The maintainer asked for this

**Map code**: I2. **Needs**: I1 (stock levels)

**Input**: User description: "Many buyers cannot reserve more units than exist."

## User Scenarios & Testing *(mandatory)*

A **reservation** holds pieces on the shelf for an order. They are still there, but nobody else can buy them. What is left is **available**.

Orders (O1) do not exist yet. This spec has what they will use.

### User Story 1 - Reserve for an order (Priority: P1)

50 pieces of a new shoe are left, and 200 buyers order at the same moment.

**Why this priority**: it is the promise of this spec. Selling what does not exist makes buyers angry and costs money.

**Independent Test**: many orders reserve the same variant at once.

**Acceptance Scenarios**:

1. **Given** 50 pieces, **When** 200 orders want one each, **Then** exactly 50 get it, and the others learn how many are available.
2. **Given** an order with several variants, **When** one is not available, **Then** nothing is reserved.
3. **Given** an order that has a reservation, **When** the same is sent again, **Then** it counts once.
4. **Given** an order that reserves, **When** saving the order fails, **Then** nothing is reserved.
5. **Given** a gift card, **When** it is ordered, **Then** it needs no stock.

---

### User Story 2 - Release or ship (Priority: P1)

One buyer cancels. Another one gets a parcel.

**Why this priority**: without it, pieces would be held forever.

**Independent Test**: reserve, then release and ship, and compare levels, reservations and the history.

**Acceptance Scenarios**:

1. **Given** a reservation, **When** the order is cancelled, **Then** the pieces are available again, once.
2. **Given** a reservation of 3, **When** a parcel with 2 leaves, **Then** the level is 2 lower, 1 is still reserved, and the history has the order.
3. **Given** a reservation of 3, **When** a parcel with 4 should leave, **Then** this is refused.

---

### User Story 3 - Which locations sell in a market (Priority: P2)

The shop in Europe sends from Paris, and from Lyon if Paris has nothing. Tokyo only sends to Japan.

**Why this priority**: a shop with one location needs it only once.

**Independent Test**: set the locations of two markets, and reserve in each.

**Acceptance Scenarios**:

1. **Given** Paris before Lyon, **When** both have the whole order, **Then** Paris sends it.
2. **Given** that only Lyon has the whole order, **When** it is reserved, **Then** Lyon sends all of it, so that it is one parcel.
3. **Given** that no location has the whole order, **When** all together have it, **Then** it is split.
4. **Given** pieces in Tokyo only, **When** a buyer in Europe orders, **Then** there is nothing available.

### Edge Cases

- Staff count fewer pieces than are reserved: the count is saved, because it is the truth. Nothing is available, and staff see which orders hold the pieces.
- A parcel should leave, but the level is too low: refused. The goods are there, so the level is wrong, and staff correct it first.
- An order comes while staff count: the count is not refused, because the order has not changed what is on the shelf.
- A variant that nobody has counted: nothing is available.
- A market without locations: nothing is available.
- Staff remove a location from a market: its reservations stay.
- Two orders want the same variants in another order: neither waits for the other forever.
- The same order is released twice, or at the same moment by two callers: it counts once.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Staff MUST be able to set the locations of a market in their order, from none to 100. The same location MAY be in several markets.
- **FR-002**: Available MUST be the level without the reserved pieces, never below zero, added up over the locations of the market.
- **FR-003**: An order MUST be able to reserve 1 to 1,000 variants in the same transaction in which it is saved. Everything is reserved or nothing. More than is available MUST never be reserved.
- **FR-004**: A refused reservation MUST say for each variant how many are available.
- **FR-005**: The first location with the whole order MUST get it. If there is none, each variant goes to the first location with all of its pieces, and only otherwise it is split, in the order of the locations.
- **FR-006**: Variants that are not shipped MUST need no stock.
- **FR-007**: The same reservation of an order MUST count once. A different one for the same order MUST be refused. An order MUST be able to release what is left of its reservation, once.
- **FR-008**: A parcel MUST take its pieces from the reservation and from the level together, with an entry in the history that has the order. It MUST NOT take more than is reserved.
- **FR-009**: A reservation MUST NOT stop staff from counting or correcting the level, also below what is reserved.
- **FR-010**: Staff MUST see how many pieces are reserved, and for which orders. Other modules MUST be able to read what is available. Every change MUST be in the change log.

### Key Entities

- **Reservation**: pieces of a variant at a location, held for an order.
- **Locations of a market**: where its orders are sent from.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: When 200 orders want one of 50 pieces at the same time, exactly 50 succeed. After random orders, cancellations, parcels and counts at the same time, the reserved pieces are always those of the orders.
- **SC-002**: An order with 100 variants is reserved within 50 ms in 99 of 100 cases, with 10 locations and 1,000,000 levels.
- **SC-003**: Not one of at least 10,000 random orders is sent from other locations than in a slow and simple calculation.

## Assumptions

- An order is a number here. O1 gives it.
- A cart reserves nothing. Most carts are never ordered, and would hold pieces that others want to buy.
- Reservations do not end by themselves. O2 and O3 release those of orders that were never paid.
- Selling without stock, such as pre-orders, can come later.
- The nearest location or the cheapest parcel can come with shipping (S1).
- If a program outside sends levels, it must send what is on the shelf, with the reserved pieces.
