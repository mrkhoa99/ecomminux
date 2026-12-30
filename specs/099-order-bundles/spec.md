# Feature Specification: Order a bundle

**Feature Branch**: `099-order-bundles`

**Created**: 2026-12-30

**Status**: Draft. To be built later

**Map code**: O8. **Needs**: A5, O1 (place an order), O2 (finish an order), O5 (cancel an order), I2 (stock reservation)

**Input**: "I think we can build the bundle product later. For now, please create specs for it, following the Magento bundle product." This spec sells the bundle, in the module `sales`.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - The stock of the parts is taken (Priority: P1)

A set needs 1 pan and 2 mugs from the shelf.

**Independent Test**: order sets and single mugs until nothing is left.

**Acceptance Scenarios**:

1. **Given** 10 pans and 6 mugs, **When** a buyer orders 3 sets, **Then** 3 pans and 6 mugs are reserved, and nobody can order a single mug.
2. **Given** 20 buyers who want the last set at once, **When** all order, **Then** exactly one gets it, and no part is reserved for the others.

### User Story 2 - The order keeps what was in it (Priority: P1)

Staff change the set next week.

**Independent Test**: order a set, change it, and read the order.

**Acceptance Scenarios**:

1. **Given** an order with camera A, **When** staff take camera A out of the bundle and rename it, **Then** the order still has the old name, the option and the price.
2. **Given** a cancelled order, **When** the parts go back, **Then** each variant has as many pieces as before.

### Edge Cases

- **The same variant in two options, or also alone in the cart**: it is reserved once with all its pieces.
- **The choice is not allowed any more when the buyer orders**: nothing is ordered, and the answer names the line.
- **A clean-up of personal data (U6)**: the parts stay, because they say nothing about a person.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: An order MUST keep each bundle as one line, and below it each part with option, name, article number, pieces, and its price, discount and tax if the price comes from the parts.
- **FR-002**: An order MUST keep whether the price comes from the parts, and whether the bundle is sent together. Later changes of the bundle MUST NOT change an order.
- **FR-003**: The parts MUST be reserved, and never the bundle. Pieces of the same variant MUST be added up over the whole order.
- **FR-004**: The order and the reservation of all parts MUST be saved together, or nothing of it.
- **FR-005**: The choice MUST be checked again in the transaction of the order.
- **FR-006**: Cancelling an order or a payment that fails MUST give back all parts, once.
- **FR-007**: Other modules MUST be able to read the lines and the parts of an order. Reading lines as before MUST still work, and MUST give each bundle once.
- **FR-008**: Buyers and staff MUST see the parts below their bundle.
- **FR-009**: Placing an order with more than 1,000 different variants MUST be refused with a clear reason.

### Key Entities

- **Order line**: can now have parts.
- **Order part**: a copy of a chosen part.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: After 1,000 random orders of bundles and single variants by many callers at once, no variant is sold more often than it exists, and after cancelling all of them the stock is the same as before.
- **SC-002**: An order with 20 bundles of 5 parts takes less than 200 ms in 99 of 100 cases, without the companies outside.

## Assumptions

- As decided for orders, the picture and the description of a product are not kept.
- The whole order is cancelled, as in O5. Taking one part out of an order comes later, for all lines.
