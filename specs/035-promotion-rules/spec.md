# Feature Specification: Promotion rules

**Feature Branch**: `035-promotion-rules`

**Created**: 2026-12-27

**Status**: Written without separate approval. The maintainer asked for this

**Map code**: M1. **Needs**: P3 (price calculation)

**Input**: User description: "A discount applies with a reason and never passes its limit."

## User Scenarios & Testing *(mandatory)*

A **promotion** makes a cart cheaper, such as "10% off all shirts" or "buy 2, get 1 free". A price list sets the price of a variant. A promotion looks at the whole cart, and takes a
**discount** from its lines.

Carts do not exist yet (A1). Until then, staff can try a promotion with a list of variants and quantities. The cart will use the same calculation.

### User Story 1 - Money off (Priority: P1)

A staff member prepares "10% off everything in Shirts, at most EUR 50, from EUR 100 on" for next week.

**Why this priority**: it is the most common promotion.

**Independent Test**: add promotions, try carts before, during and after them, and compare with a calculation by hand.

**Acceptance Scenarios**:

1. **Given** 10% off, **When** staff try a cart of EUR 80.00, **Then** the discount is EUR 8.00. The answer names the promotion, and says how much of it is on each line. The parts add up exactly.
2. **Given** 10% off with a limit of EUR 50.00, **When** the cart costs EUR 800.00, **Then** the discount is EUR 50.00.
3. **Given** EUR 20.00 off, **When** the cart costs EUR 15.00, **Then** the discount is EUR 15.00. Nobody gets money back.
4. **Given** a promotion for a category, **When** a cart has products inside it, in a category below it and elsewhere, **Then** only the first two are cheaper.
5. **Given** a promotion from EUR 100.00 on, **When** its products cost less, **Then** there is no discount, and the answer says why.
6. **Given** a promotion with a start and an end, **When** staff ask for a moment, **Then** it counts from its start on, and not at its end any more. Without a start it is a draft.

---

### User Story 2 - Buy 2, get 1 free (Priority: P2)

A shopper puts three shirts for EUR 20.00, 15.00 and 10.00 into the cart, and the one for EUR 10.00 is free.

**Why this priority**: shops use it often, but money off is enough to begin with.

**Independent Test**: try carts with 2 to 7 pieces on one or several lines.

**Acceptance Scenarios**:

1. **Given** "buy 2, get 1", **When** a cart has 2, 3, 5 and 6 pieces, **Then** 0, 1, 1 and 2 are free.
2. **Given** pieces with different prices, **When** some are free, **Then** they are the cheapest.
3. **Given** a promotion for some products, **When** the cart has others, **Then** those do not count, and are not free.

---

### User Story 3 - Several promotions (Priority: P1)

"10% off everything" and "EUR 5 off mugs" run in the same week. Staff decide whether a buyer can have both.

**Why this priority**: without a clear rule, two promotions give a discount that nobody has planned.

**Independent Test**: random promotions and carts. The answer is equal to that of a slow and simple program.

**Acceptance Scenarios**:

1. **Given** two promotions that cannot be combined, **When** both fit, **Then** only the one with the larger discount counts, and the answer says so about the other one.
2. **Given** two that can be combined, **When** both fit, **Then** both count. The second one gets what the first one has left.
3. **Given** some of both kinds, **When** they fit, **Then** either all that can be combined count, or a single other one, whichever is cheaper for the buyer.
4. **Given** the same cart, promotions and moment, **When** it is calculated again, **Then** everything in the answer is the same.

### Edge Cases

- A category of a promotion is deleted: the promotion does not suddenly count for everything. If nothing else is left, it counts for nothing.
- Two promotions have the same discount: those that can be combined win, and then the older one.
- A line costs nothing already: it gets no part of a discount.
- A variant in the cart has no price: it is not part of the calculation, and the answer shows that it has none.
- A promotion is changed while it runs: the change counts at once. Orders will keep their own record (O4).
- Two staff members change the same promotion: the second one must read it again.
- A percentage of a price with half a cent: rounded once for each promotion, and a half goes up.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Staff MUST be able to add a promotion to a market, and to change everything of it except the market. It has a name, a start and an end. Without a start it is a draft.
- **FR-002**: A promotion MUST have exactly one kind of discount: a percentage, an amount, or free pieces after a number of bought ones.
- **FR-003**: Staff MUST be able to limit a promotion to products and to categories, with everything inside them. Without both, it is for all.
- **FR-004**: Staff MUST be able to set from which value of its products on a promotion counts, before any discount.
- **FR-005**: Staff MUST be able to set the largest discount of a percentage or of free pieces for one cart. No discount MUST pass it, or what the lines still cost.
- **FR-006**: Free pieces MUST be the cheapest ones of the promotion. A free piece MUST NOT count for another promotion with free pieces.
- **FR-007**: Either all fitting promotions that can be combined MUST count, or one that cannot, whichever has the larger discount. The order MUST be: free pieces, percentages, amounts, and then the older first.
- **FR-008**: The answer MUST have each discount with its promotion and its part on each line, and for each other running promotion why it does not count. The parts MUST add up exactly.
- **FR-009**: The calculation MUST depend only on its input. Staff MUST be able to try it for up to 100 lines, now or at a later moment. Other modules MUST be able to use it.
- **FR-010**: Reading and changing promotions MUST have their own permissions. Every change MUST be in the change log.

### Key Entities

- **Promotion**: a name, a market, a period, a kind of discount, and to what it applies.
- **Discount**: what a promotion takes from a cart, with a part for each line.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: Not one of at least 10,000 random carts differs from a slow and simple calculation. No discount passes its limit, and no line costs less than zero.
- **SC-002**: A cart with 100 lines and 100 running promotions is calculated within 50 ms in 99 of 100 cases, with its prices.
- **SC-003**: While 10 callers change the same promotion, no accepted change is lost.

## Assumptions

- **Coupon codes** and how often a promotion can be used are M2. Every running promotion here counts for all buyers.
- Customer groups come after U2, and free shipping after S1.
- Promotions count on top of price lists. A sale price does not stop a promotion.
- Lists and product pages do not show promotions, because they depend on the cart.
- Promotions are not deleted. Staff can end them or make them drafts.
- Times are in UTC.
