# Feature Specification: Coupon codes

**Feature Branch**: `036-coupon-codes`

**Created**: 2026-12-27

**Status**: Written without separate approval. The maintainer asked for this

**Map code**: M2. **Needs**: M1 (promotion rules)

**Input**: User description: "A code with 100 uses cannot be used 101 times."

## User Scenarios & Testing *(mandatory)*

A **coupon code** is a word such as `SUMMER10`. A buyer enters it in the cart, and gets a promotion that others do not get. Staff can limit how many orders can use a code.

Carts (A1) and orders (O1) do not exist yet. This spec has what they will use. Until then, staff can try a cart with codes.

### User Story 1 - A promotion only with a code (Priority: P1)

A staff member prepares "10% off with SUMMER10" for a newsletter.

**Why this priority**: without it, a code has no meaning.

**Independent Test**: add a promotion that needs a code, add codes, and try carts with and without them.

**Acceptance Scenarios**:

1. **Given** a promotion that needs a code, **When** a cart has no code, **Then** the promotion does not count, and the answer does not name it.
2. **Given** its code `SUMMER10`, **When** a buyer enters `summer10`, **Then** the promotion counts, with all rules of promotions.
3. **Given** a code that does not count, **When** a buyer enters it, **Then** the answer says why: it is unknown, stopped or used up, its promotion is not running, or the cart does not fit.
4. **Given** two codes of the same promotion, **When** a cart has both, **Then** the discount counts once, and only one code is used.

---

### User Story 2 - A limited number of uses (Priority: P1)

The first 100 orders with `EARLY` get a discount.

**Why this priority**: it is the promise of this spec. Too many uses cost the shop money.

**Independent Test**: many orders use the same code at the same moment.

**Acceptance Scenarios**:

1. **Given** a code with 100 uses, **When** 200 orders use it at the same time, **Then** exactly 100 succeed, and the others learn that it is used up.
2. **Given** an order that uses a code, **When** saving the order fails, **Then** the use does not count.
3. **Given** an order that has used a code, **When** the same order is sent again, **Then** it counts once.
4. **Given** an order that is cancelled, **When** its codes are given back, **Then** another order can use them.
5. **Given** a used-up code, **When** staff allow more uses, **Then** it counts again.

---

### User Story 3 - Many codes for one promotion (Priority: P2)

Each reader of the newsletter gets a code of their own, for one order.

**Why this priority**: it stops one buyer from sharing a code with everybody, but one code for all is enough to begin with.

**Independent Test**: add 1,000 codes at once, and use one of them twice.

**Acceptance Scenarios**:

1. **Given** a promotion that needs a code, **When** staff send 1,000 codes, **Then** all are saved, or none if one of them is wrong or taken.
2. **Given** many codes, **When** staff stop one, **Then** the others still count.

### Edge Cases

- Staff change a promotion and forget that it needs a code: it can never become a promotion for everybody by accident.
- Staff lower the limit below the uses that a code already has: it is used up, and no order loses its discount.
- A promotion ends while a buyer is ordering: the order is refused, and the buyer sees the new total.
- Two orders use the same two codes in another order: neither waits for the other forever.
- Two staff members add the same code at the same time: one of them learns that it is taken.
- The same code in two markets: allowed. They are two codes.
- A better promotion counts instead of the one with the code: the code is not used.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Staff MUST be able to say that a new promotion needs a code. This MUST never change afterwards.
- **FR-002**: Staff MUST be able to add 1 to 1,000 codes at once to such a promotion. A code has 3 to 50 letters without accents, digits, `-` and `_`. Large and small letters MUST be the same. A code MUST be unique in its market.
- **FR-003**: Staff MUST be able to limit in how many orders a code can be used, to change this, and to stop a code and start it again.
- **FR-004**: A cart MUST be able to have up to 10 codes. A promotion that needs a code MUST count only with one that is known, not stopped and not used up. Then all rules of promotions apply to it.
- **FR-005**: The answer for a cart MUST have for each code whether it counts, or why not. It MUST NOT name a promotion whose code is missing.
- **FR-006**: An order MUST be able to use its codes in the same transaction in which it is saved. A code MUST NOT be used by more orders than allowed. A use that is refused MUST say which code and why.
- **FR-007**: The same order MUST count once for a code. An order MUST be able to give its codes back, once.
- **FR-008**: Staff MUST see the codes of a promotion with their uses. Every change and every use MUST be in the change log. The permissions MUST be those of promotions.

### Key Entities

- **Coupon**: a code of one promotion, with its limit and its number of uses.
- **Use**: an order that has used a coupon.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: When 200 orders use a code with 100 uses at the same time, exactly 100 succeed. After random uses, failures and returns at the same time, the number of uses is always that of the orders that have the code, and never above the limit.
- **SC-002**: A cart with 100 lines, 100 running promotions and 10 codes is calculated within 50 ms in 99 of 100 cases, in a shop with 100,000 codes and 10,000 promotions that need one.
- **SC-003**: Not one of at least 10,000 random carts with codes differs from the slow and simple calculation of M1.

## Assumptions

- **Once per customer** needs customer accounts, so it comes after U1.
- A promotion **without** a code has no limit of uses. Every order of a sale would wait for the one before it. For "the first 100 orders", give it a code.
- Staff bring their own codes. The platform does not make random ones yet.
- Someone can try to guess codes. The cart (A1) must limit how often a visitor can try, and the guide tells staff to use long codes if each is for one person.
- An order is a number here. O1 gives it.
- Codes are not deleted. Staff can stop them.
