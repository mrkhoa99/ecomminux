# Feature Specification: Guest flag of an order

**Feature Branch**: `087-guest-flag`

**Created**: 2026-12-30

**Status**: Built. Written without separate approval. The maintainer asked for the flag, and for 0 and 1

**Map code**: O7. **Needs**: O1 (place an order), U1 (customers)

**Input**: "We should have a guest checkout flag for order. We should just 0 or 1, not yes/no."

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Staff see who has ordered (Priority: P1)

Staff see on each order if it is from a guest or from a customer, and from which one. They can list only one kind.

**Why this priority**: the order knew it already, but nobody could see it. Exporting and deleting the data of a customer (U5) needs it, too.

**Independent Test**: order as a guest and as a customer, and read the list with and without the filter.

**Acceptance Scenarios**:

1. **Given** an order of a guest, **When** staff read it, **Then** `guest` is 1 and there is no customer.
2. **Given** an order of a customer, **When** staff read it, **Then** `guest` is 0, and `customer` is the number of the customer.
3. **Given** orders of both, **When** staff filter by 0 or 1, **Then** every page has only this kind.
4. **Given** orders from before this feature, **When** the shop is updated, **Then** they have the right values, too.

### Edge Cases

- **A guest orders and registers later**: the order stays one of a guest.
- **The account of a customer is deleted later**: the order stays one of a customer. U5 keeps a list of these orders.
- **Another value in the filter**: it is refused, so nobody takes a full list for a filtered one.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Each order MUST have a `guest` that is the number 1 or 0, in the database and in the API.
- **FR-002**: An order of a customer MUST have the number of the customer.
- **FR-003**: Both MUST always fit the one who has ordered. Nothing can set them.
- **FR-004**: Staff MUST be able to list only the orders with `guest` 1 or 0. Another value MUST be refused.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: Old and new orders have the right value, without any work of the operator.
