# Feature Specification: Price of a bundle

**Feature Branch**: `095-bundle-prices`

**Created**: 2026-12-30

**Status**: Draft. To be built later

**Map code**: C20. **Needs**: C9, P3 (price calculation), P5 (customer groups)

**Input**: "I think we can build the bundle product later. For now, please create specs for it, following the Magento bundle product." This spec says what a choice costs.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - The price comes from the parts (Priority: P1)

Staff do not enter a price for the bundle. It costs what its parts cost.

**Independent Test**: calculate a bundle, change the price of a part, and calculate again.

**Acceptance Scenarios**:

1. **Given** a camera for 500 and two batteries for 20 each, **When** a buyer chooses them, **Then** the bundle costs 540.
2. **Given** batteries that cost 15 from 10 pieces on, **When** a buyer takes 5 bundles with two batteries, **Then** each battery costs 15.
3. **Given** a part without a price in the market, **When** it is chosen, **Then** the bundle has no price, and it is not counted as zero.

### User Story 2 - The bundle has its own price (Priority: P1)

A basic price counts for the bundle, and each part can add something.

**Independent Test**: use an amount, a percentage and nothing for three parts.

**Acceptance Scenarios**:

1. **Given** a bundle for 100, a part with an amount of 10 and one with 5 percent, **When** both are chosen once, **Then** the bundle costs 115.
2. **Given** a part that costs 80 by itself, without an extra price in the bundle, **When** it is chosen, **Then** the bundle does not cost more.

### User Story 3 - The bundle is cheaper than its parts (Priority: P2)

Staff give a percentage off the bundle for some time, or from a number of bundles on.

**Independent Test**: set both, and calculate before, during and after the period.

**Acceptance Scenarios**:

1. **Given** parts for 540 and 10 percent off this week, **When** a buyer looks this week, **Then** the bundle costs 486, and the former price is 540.
2. **Given** 10 percent off now, and 15 percent off from 3 bundles on, **When** a buyer takes 3, **Then** 15 percent counts, and not both.

### Edge Cases

- **Two reductions**: the larger one counts, as in Magento. They are not added.
- **A part is cheaper today by its own price list**: this counts too if the price comes from the parts. The reduction of the bundle is taken from that price.
- **The buyer decides the number of pieces**: the extra price of a part is for one piece.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: If the price comes from the parts, the price of a bundle MUST be the sum of the prices that its parts have now, each for all its pieces in all bundles of the line.
- **FR-002**: If the bundle has its own price, it MUST be the price of its variant by P3, and the extra prices of the chosen parts. The prices that the parts have by themselves MUST NOT count.
- **FR-003**: The extra price of a part MUST be an amount or a percentage of the bundle's own price, for one piece. Staff MUST be able to set another one for each market.
- **FR-004**: Staff MUST be able to set a percentage off a bundle for each market, with a start and an end, and from a number of bundles on, also for a customer group. The largest that fits MUST count, and only one.
- **FR-005**: A chosen part without a price MUST leave the bundle without a price.
- **FR-006**: The answer MUST have the price of each part, and they MUST add up exactly with the bundle's own price to the total. Rounding MUST follow P3.
- **FR-007**: The answer MUST have the reasons, and the former price only if it is higher.
- **FR-008**: The calculation MUST depend only on its input, and MUST be the same for lists, carts, orders and staff.
- **FR-009**: Everybody MUST be able to ask for the price of a choice in an open channel, without learning later prices.
- **FR-010**: Changing prices MUST have its own permission. Every change MUST be in the change log.

### Key Entities

- **Extra price**: what a part adds to a bundle with its own price.
- **Reduction**: a percentage off a bundle, with a period, a number and a group.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: Not one of 10,000 random choices differs from a slow and simple calculation, and all add up exactly.
- **SC-002**: The price of a choice with 20 parts is ready in less than 50 ms in 99 of 100 cases.

## Assumptions

- In Magento, special and tier prices of a bundle are percentages, also if it has its own price. Here, a bundle with its own price can also be in a price list with an amount, because P2 has this already.
- Percentages have up to 4 decimals, as in taxes.
- Promotions and coupons are not a price. They are in A5.
