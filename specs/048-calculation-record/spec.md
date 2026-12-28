# Feature Specification: Calculation record

**Feature Branch**: `048-calculation-record`

**Created**: 2026-12-28

**Status**: Written without separate approval. The maintainer asked for this

**Map code**: O4. **Needs**: O2 (finish an order)

**Input**: User description: "A past order can be calculated again with the same result."

## User Scenarios & Testing *(mandatory)*

Months after an order, somebody asks why it cost this much: a buyer, an accountant or a tax office. By then, prices, promotions and tax rates are others. So each
order keeps the facts of its moment, and the shop can calculate it again from them. An order that is saved without its facts can never be explained.

### User Story 1 - Calculate a past order again (Priority: P1)

A staff member opens a past order, and sees that a new calculation gives the same result.

**Why this priority**: it is what the spec is for.

**Independent Test**: orders, then other prices, promotions, shipping and taxes, then the calculation.

**Acceptance Scenarios**:

1. **Given** an order, **When** all prices, promotions, methods and tax rates change or are gone, **Then** the calculation gives the same amounts for each line, discount, shipping, tax and the total.
2. **Given** a shipping or tax company that has answered for the order, **When** it is calculated again, **Then** its answer from then counts, and nobody asks it.
3. **Given** a rule of another module that has changed a price, **When** the module is gone, **Then** the result is the same.

---

### User Story 2 - See why (Priority: P2)

A staff member sees the facts: how each price came about, which promotions counted, the terms of the shipping, and the tax rates.

**Why this priority**: the answer to a question needs the reasons, and not only the amounts.

**Independent Test**: the facts of an order with everything.

**Acceptance Scenarios**:

1. **Given** an order with a sale price, a code, shipping and tax, **When** staff read the calculation, **Then** each of them is there.
2. **Given** a buyer, **When** the buyer reads the own order or the totals, **Then** the facts are not there.

---

### User Story 3 - Later versions give the same (Priority: P2)

A developer changes the calculation. Old orders still give the same result.

**Why this priority**: otherwise a repair of today changes the past.

**Independent Test**: saved examples of this version, in the tests.

**Acceptance Scenarios**:

1. **Given** examples from this version, **When** a developer changes how something is calculated, **Then** a test fails.
2. **Given** a saved amount that does not fit the facts, **When** the order is calculated again, **Then** the answer names what differs.

### Edge Cases

- Orders from before this version: there are no facts, and the answer says so.
- An order that costs nothing, or ships nothing, has a calculation too.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Each new order MUST keep the facts of its calculation, saved together with the order or not at all.
- **FR-002**: The facts MUST be exactly those that gave the total which the buyer has seen.
- **FR-003**: Calculating again MUST use only these facts and the code, and never settings, prices, the time or a company.
- **FR-004**: It MUST use the same code as a cart.
- **FR-005**: Answers from other modules and companies MUST be kept as facts.
- **FR-006**: Staff MUST see the facts, the new result, and what differs from the order.
- **FR-007**: Buyers MUST NOT see the facts.
- **FR-008**: The facts MUST have a version, and an unknown version MUST be an error and not a wrong result.
- **FR-009**: Nothing MUST change the facts of an order.

### Key Entities

- **Calculation record**: the facts of one order.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: 1,000 random orders, placed while prices change, give the same result after all settings are others.
- **SC-002**: Placing an order with 20 lines still takes less than 150 ms in 99 of 100 cases.

## Assumptions

- The record has no name, email or street. The country and the postcode are in it, because shipping and tax need them.
- Which price list was the lowest is a fact, with its price. All lists of that moment are not kept.
