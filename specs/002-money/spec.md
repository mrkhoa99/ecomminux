# Feature Specification: Money

**Feature Branch**: `002-money`

**Created**: 2026-12-24

**Status**: Approved

**Map code**: F2. **Needs**: F1 (module setup)

**Input**: User description: "Break the core modules into small specs. This one gives every module the same exact way to hold and calculate money."

## User Scenarios & Testing *(mandatory)*

The users of this spec are the developers of price, tax, promotion, cart and order modules. Shoppers
and merchants see the result: totals that always add up.

### User Story 1 - Calculate exact totals (Priority: P1)

A developer adds, subtracts and multiplies amounts, and the result is exact.

**Why this priority**: every price and order depends on it.

**Independent Test**: run a table of calculations with known answers in several currencies.

**Acceptance Scenarios**:

1. **Given** USD 0.10 and USD 0.20, **When** they are added, **Then** the result is exactly USD 0.30.
2. **Given** an amount in USD and one in EUR, **When** they are added, **Then** the calculation is refused with a clear error.
3. **Given** JPY (no decimals), USD (two) and KWD (three), **When** amounts are created, **Then** each accepts only its own number of decimals.

---

### User Story 2 - Split an amount fairly (Priority: P1)

A developer divides an order discount across several lines. The parts add up to the original.

**Why this priority**: splits are where a missing cent usually appears.

**Independent Test**: split random amounts many ways and compare the sum with the original.

**Acceptance Scenarios**:

1. **Given** USD 10.00, **When** it is split into three equal parts, **Then** the parts are 3.34, 3.33 and 3.33.
2. **Given** USD 10.00 and lines of USD 75 and USD 25, **When** it is split by line value, **Then** the parts are 7.50 and 2.50.
3. **Given** the same split run again, **When** the results are compared, **Then** they are identical.

---

### User Story 3 - Use very small unit prices (Priority: P2)

A merchant sells screws at USD 0.0125 each. The line total is rounded once, at the end.

**Why this priority**: it is needed in wholesale, but not for a first shop.

**Independent Test**: calculate lines with small unit prices and compare them with known totals.

**Acceptance Scenarios**:

1. **Given** a unit price of USD 0.0125, **When** 1,000 are bought, **Then** the line total is USD 12.50.
2. **Given** a unit price of USD 0.0125, **When** 1 is bought, **Then** the line total is USD 0.01.

### Edge Cases

- A result is too large to hold: the calculation is refused, never wrapped or cut.
- Negative amounts: allowed for discounts and refunds, and split by the same rules.
- A split where every weight is zero, or with no parts: refused.
- An unknown currency code: refused.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Every amount MUST have a currency from the supported list.
- **FR-002**: An amount MUST be held exactly, in the smallest unit of its currency.
- **FR-003**: Adding, subtracting or comparing different currencies MUST be refused.
- **FR-004**: A calculation that is too large MUST return an error.
- **FR-005**: The platform MUST support unit prices with up to 6 decimals, as a separate kind of value from an amount.
- **FR-006**: Turning a unit price or percentage into an amount MUST round once, with a stated rounding rule.
- **FR-007**: The default rounding rule MUST be half away from zero, so 0.125 becomes 0.13 and -0.125 becomes -0.13.
- **FR-008**: The parts of a split MUST always add up to the original amount.
- **FR-009**: Units left over from a split MUST go to the parts with the largest remainders, and to the earlier part when they are equal.
- **FR-010**: Saving or sending an amount and reading it back MUST give the same amount and currency.

### Key Entities

- **Amount**: an exact quantity of money in one currency.
- **Unit price**: a price for one item, which can be smaller than the currency's smallest unit.
- **Currency**: a code and its number of decimals.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: In 1,000,000 random splits, the parts add up to the original every time.
- **SC-002**: Every calculation in the agreed example table gives the exact expected answer.
- **SC-003**: No amount changes after being saved and read, for every supported currency.
- **SC-004**: Mixing two currencies is refused in every operation that takes two amounts.

## Assumptions

- The currency list follows ISO 4217.
- Converting between currencies is out of scope. Each market has its own prices.
- Showing amounts in a local format is the storefront's job.
- Rules for rounding tax belong to spec T1. They use the rounding choices defined here.
