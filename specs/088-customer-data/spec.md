# Feature Specification: Delete and export the data of a customer

**Feature Branch**: `088-customer-data`

**Created**: 2026-12-30

**Status**: Built. Written without separate approval. The maintainer decided what stays

**Map code**: U5. **Needs**: U1, U3 (customers), O2 (orders), N1 (invoices), O7 (guest flag)

**Input**: A customer can get all their data, and have the account deleted. "Order, invoices, shipments, credit memo: we should keep the customer info. We should have a table to
keep track of the orders which are having deleted customers. It's easy to delete them later."

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A customer has the account deleted (Priority: P1)

A customer deletes the own account with the password, or asks staff to do it.

**Independent Test**: delete a customer with orders, and search the whole database for the name.

**Acceptance Scenarios**:

1. **Given** a customer who is signed in, **When** they send the right password, **Then** the account, the addresses, the sign-ins and the cart are gone, and every device is signed out.
2. **Given** orders, invoices, credit notes and parcels of the customer, **When** the account is deleted, **Then** nothing in them changes.
3. **Given** a wrong password, **When** a customer or a thief of a session sends it, **Then** nothing is deleted.
4. **Given** an order that is placed at the same moment, **When** the account is deleted, **Then** the deletion waits, and the order is in the list of story 2.

### User Story 2 - Staff find the orders of deleted customers (Priority: P1)

Staff see which orders belong to customers who are gone, since when, and how old each order is.

**Independent Test**: delete a customer with two orders, and read the list.

**Acceptance Scenarios**:

1. **Given** a deleted customer with orders, **When** staff read the list, **Then** it has each order, with the old number of the customer and both dates.
2. **Given** an error while the list is written, **When** an account is deleted, **Then** nothing is deleted.

### User Story 3 - A customer gets all their data (Priority: P2)

A customer who is signed in, or staff for them, gets one JSON answer with everything.

**Independent Test**: export a customer who has a bit of everything.

**Acceptance Scenarios**:

1. **Given** a customer, **When** they export, **Then** they get their account, addresses, sign-ins, cart, choices, orders, payments, invoices, parcels and downloads.
2. **Given** other customers, **When** one exports, **Then** nothing of the others is in it, and no secret.

### Edge Cases

- **Guest orders**: they have no account, so they are not in the list. Staff search them by the email address.
- **A customer who ordered as a guest first**: those orders belong to the guest, and are not in the export or the list.
- **An order that is not finished**: it goes on, but the buyer cannot read it any more.
- **Logs and backups**: they are never changed. The guide says so.
- **The same email address registers again**: it is a new customer with a new number, who gets nothing of the old one.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: A customer MUST be able to delete the own account, only with the password. Wrong ones count as for signing in.
- **FR-002**: Staff MUST need a permission of its own to delete, and another one to export.
- **FR-003**: A deletion MUST remove the account, addresses, sessions, known devices, codes for a new password, carts and choices of the checkout.
- **FR-004**: A deletion MUST NOT change orders, payments, invoices, credit notes, parcels or started downloads.
- **FR-005**: The orders of the customer MUST be in a list for staff, with the date of the order and of the deletion. The list has no name or address of its own.
- **FR-006**: All of this MUST be one transaction. No request of the customer that has begun may leave something behind.
- **FR-007**: The export MUST have everything that modules have about the customer, and no secret. If a part fails, there MUST be an error and no answer with a gap.
- **FR-008**: Other modules MUST be able to add their part to the export and to the deletion.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: After a deletion, a search of every table finds the name and the email address only in orders, invoices and credit notes.
- **SC-002**: Those documents are the same before and after, in every column.
