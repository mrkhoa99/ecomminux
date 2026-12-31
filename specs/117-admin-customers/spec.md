# Feature Specification: Customers in the admin

**Created**: 2026-12-31

**Status**: Building

**Map code**: W9. **Needs**: W6 (orders in the admin), U1 (accounts), and the specs for addresses (062), groups (059) and the data of a customer (088)

**Input**: "Write the W9 spec and start building it": staff find a customer, and see their orders and addresses. They can export or delete the customer's data.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Find a customer (Priority: P1)

**Independent Test**: two customers in different groups, one with an address and an order.

**Acceptance Scenarios**:

1. **Given** an email address, **When** staff look for it, **Then** they see the customer who has it now, also with other capital letters.
2. **Given** a group, **When** staff choose it, **Then** they see only its customers.
3. **Given** a customer, **When** staff open them, **Then** they see the name, the email address, the group, since when they have the account, and the saved addresses.
4. **Given** an order of a customer, **When** staff open the order, **Then** they get from there to the customer.

### User Story 2 - See the orders of a customer (Priority: P1)

**Independent Test**: a customer orders, then a guest orders with the same email address.

**Acceptance Scenarios**:

1. **Given** both orders, **When** staff open the customer, **Then** only the order of the account is there.
2. **Given** a customer who has changed the email address, **When** staff open them, **Then** the orders from before are there too.

### User Story 3 - Answer a request about personal data (Priority: P1)

**Independent Test**: export a customer, then delete the account.

**Acceptance Scenarios**:

1. **Given** a customer, **When** staff export the data, **Then** they get one file with everything that the shop has about this customer.
2. **Given** a customer, **When** staff delete them, **Then** they read first what is deleted and what stays, and must confirm it.
3. **Given** a deletion, **When** it is done, **Then** the account is gone, and the orders are still there.

### User Story 4 - Change the group (Priority: P2)

**Independent Test**: move a customer to another group.

**Acceptance Scenarios**:

1. **Given** a customer, **When** staff choose another group, **Then** the page shows it, and the customer is no longer in the old one.

### Edge Cases

- **The answer is lost** after a deletion: sending the same again says that it is done.
- **An order of a deleted customer** still links to the customer. That page says that there is no such customer any more.
- **Nobody has the email address**: the page says so, and that guests are not in the list.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Customers MUST be pages of the module `customer`. Their orders MUST be a part of the module `sales`, in a place that other modules can use too.
- **FR-002**: Each page, part and button MUST need the permission of its request: `customer.view`, `customer.edit`, `customer.export`, `customer.delete`, `sales.view`.
- **FR-003**: Orders MUST be found by the account, and never by the email address. Anybody can write any address into an order.
- **FR-004**: The API MUST give one customer by the ID, and the orders of one customer.
- **FR-005**: The export MUST be made only when somebody asks for it, and the admin MUST NOT keep it.
- **FR-006**: A deletion MUST be asked before, with what stays.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: From an email address, staff get to the export in at most three clicks.
- **SC-002**: `npm run look` measures no problem on the new pages.

## Assumptions

- Staff look for the complete email address, as the API does. Searching by a part of the name needs an index and a spec of its own.
- Guests have no account, so they are not here. Their orders are in the list of orders.
- Adding and renaming groups, and cleaning old orders of deleted customers, stay in the API for now.
- Staff cannot change the name, the email address or the addresses. The customer does this.
