# Feature Specification: Customer addresses

**Feature Branch**: `062-customer-addresses`

**Created**: 2026-12-28

**Status**: Written without separate approval. The maintainer asked for this

**Map code**: U3. **Needs**: U1 (customer accounts)

**Input**: User description: "A customer can save and choose addresses."

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Save addresses (Priority: P1)

Anna orders for herself and for her mother. She saves both addresses in her account, and does not type them again.

**Why this priority**: it is what the spec is for.

**Independent Test**: add, change, list and delete addresses as a customer.

**Acceptance Scenarios**:

1. **Given** a customer without addresses, **When** she adds one, **Then** it is in her list, and it is her usual one.
2. **Given** a mistake, such as no city, **When** she saves, **Then** she sees which field is wrong, and nothing is saved.
3. **Given** an address, **When** she changes it on two devices, **Then** the second one is told that it has changed.
4. **Given** an address of somebody else, **When** a customer reads, changes or deletes it, **Then** it does not exist.

---

### User Story 2 - Choose an address (Priority: P1)

At the checkout, the usual address is filled in. Anna can choose the one of her mother with one click.

**Why this priority**: saved addresses are of no use if nobody can order with them.

**Independent Test**: save two addresses, choose one, and place an order with it.

**Acceptance Scenarios**:

1. **Given** two addresses, **When** she makes the second one the usual one, **Then** it comes first in the list, and the other one is not the usual one any more.
2. **Given** a saved address, **When** the storefront sends its fields to the checkout and the order, **Then** they are accepted as they are.
3. **Given** the usual address is deleted, **When** she reads the list, **Then** the oldest of the others is the usual one.

### Edge Cases

- Somebody saves addresses without end: at most 50.
- Two devices make different addresses the usual one at the same moment: exactly one of them is.
- An address in a country where the shop does not sell: it can be saved, and the checkout refuses it, because another website of the shop may sell there.
- An address of an old order is changed in the account: the order keeps its own.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: A customer who is signed in MUST be able to add, change, list and delete their addresses. Nobody else MUST be able to change them.
- **FR-002**: An address MUST have a name, a street, a city and a country, and can have a company, a region, a postcode and a phone number. An address that is saved MUST have the form that the checkout and the order accept.
- **FR-003**: If there are addresses, exactly one MUST be the usual one. The first one is it at once, and the customer can choose another.
- **FR-004**: An edit of an old version MUST be refused.
- **FR-005**: A customer MUST have at most 50 addresses.
- **FR-006**: Staff with `customer.view` MUST be able to read the addresses of a customer.
- **FR-007**: Each change MUST be in the change log, without the address. An address MUST NOT be in the log or the audit record.

### Key Entities

- **Address**: a place where goods can go. It belongs to one customer.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: After 60 requests at once that add and choose addresses, a customer has at most 50, and exactly one is the usual one.

## Assumptions

- The storefront copies the chosen address into the checkout and the order. An order must keep its address anyway, so a link to the saved one would be wrong.
- Nobody checks whether an address exists. A module for this can come later.
- Staff can read addresses, but not change them. This comes with the admin, if it is needed.
- An order can only have one address, for goods and invoice. A second one for the invoice needs a change of orders, and is another spec.
- Addresses of a guest are not saved, because only the order needs them.
