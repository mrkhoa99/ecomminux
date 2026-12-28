# Feature Specification: Finish an order

**Feature Branch**: `046-finish-order`

**Created**: 2026-12-28

**Status**: Written without separate approval. The maintainer asked for this

**Map code**: O2. **Needs**: O1 (place an order)

**Input**: User description: "A payment result confirms the order or releases stock, once."

## User Scenarios & Testing *(mandatory)*

An order is pending until its payment has a result. Now the result finishes it: the order is confirmed, or it is cancelled and its goods are
free again. This happens once, also if the buyer closes the page, asks twice, or the shop stops halfway.

### User Story 1 - The buyer sees the result (Priority: P1)

After ordering, the page of the buyer asks for the payment, and shows whether the order is confirmed.

**Why this priority**: it is the normal way, and the last step of buying.

**Independent Test**: orders with each token of the test provider.

**Acceptance Scenarios**:

1. **Given** an order, **When** its payment is approved, **Then** the order is confirmed, and its goods stay reserved.
2. **Given** an order, **When** its payment is declined, **Then** the order is cancelled, its goods and codes are free again, and the buyer sees why.
3. **Given** a payment that the buyer must confirm at the bank, **When** the page asks, **Then** the order is still pending, and the answer says where to go.
4. **Given** an order that costs nothing, **When** it is placed, **Then** it is confirmed at once.
5. **Given** an order of somebody else, **When** a guest asks for its payment, **Then** the answer is the same as for an order that does not exist.

---

### User Story 2 - The page is closed (Priority: P1)

The buyer closes the page, or the answer is lost. The shop finishes the order by itself.

**Why this priority**: otherwise, goods would be held for ever, or a paid order would be forgotten.

**Independent Test**: orders that nobody asks about, with a worker.

**Acceptance Scenarios**:

1. **Given** an order whose page is closed, **When** the payment gets its result, **Then** the order is finished without the buyer.
2. **Given** an order that cannot be finished because of a mistake, **When** others are paid, **Then** they are finished as usual.
3. **Given** orders that got their result before this version, **When** the worker starts, **Then** they are finished too.

---

### User Story 3 - Once (Priority: P1)

The buyer, the worker and a repeat arrive at the same moment. The order is finished once.

**Why this priority**: goods that are released twice are sold twice.

**Independent Test**: many callers for one order, and random stops.

**Acceptance Scenarios**:

1. **Given** a declined payment, **When** 20 callers finish the order at once, **Then** its goods and codes are given back once.
2. **Given** a finished order, **When** anybody asks again, **Then** nothing changes, and the answer has the same result.

### Edge Cases

- The provider does not answer: the order stays pending. Nobody guesses.
- The last piece was held by a cancelled order: the next buyer gets it.
- A code with one use, in a cancelled order: it can be used again.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: An approved payment MUST confirm its order. Its goods and codes MUST stay as they are.
- **FR-002**: A declined payment MUST cancel its order, and give back its goods and codes, all together or not at all.
- **FR-003**: Only a pending order MUST be finished. A finished one MUST NOT change here again.
- **FR-004**: Without a final result, an order MUST stay pending.
- **FR-005**: The buyer MUST be able to ask for the payment at once, and MUST get the state of the order, the reason, and where to confirm.
- **FR-006**: An order MUST be finished without the buyer too. One that fails MUST NOT stop the others.
- **FR-007**: An order that costs nothing MUST be confirmed when it is placed.
- **FR-008**: Each finished order MUST be in the change log once, as `confirmed` or `cancelled`.

### Key Entities

- **Order**: now pending, confirmed or cancelled, with the reason if it is cancelled.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: After 1,000 random orders with approved, declined, lost and late payments, and with stops at any point, each order has the result of its payment, and stock and codes are exact.
- **SC-002**: While 20 callers finish each order at once, everything is given back once.
- **SC-003**: Finishing an order with 20 lines takes less than 50 ms in 99 of 100 cases, without the provider.

## Assumptions

- A cancelled order is not opened again. The buyer fills the cart and orders again.
- Cancelling by staff or buyers is O5. Emails come later.
- A payment that never gets a result keeps its goods. O3 finds such orders.
