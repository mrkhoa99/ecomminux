# Feature Specification: Clean old orders of deleted customers

**Feature Branch**: `092-clean-old-orders`

**Created**: 2026-12-30

**Status**: Built. Written without separate approval. The maintainer decided about invoices

**Map code**: U6. **Needs**: U5 (list of orders of deleted customers), N1 (invoices)

**Input**: "We should have a table to keep track of the orders which are having deleted customers. It's easy to delete them later." And: "Yes, leave invoices and credit memos untouched."

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Staff clean old orders (Priority: P1)

Staff choose an age, see how many orders there are, and remove the personal data from them.

**Independent Test**: clean the old order of a deleted customer, and search the whole database for the name.

**Acceptance Scenarios**:

1. **Given** old orders of deleted customers, **When** staff look at the preview, **Then** they see how many, and that invoices keep the data. Nothing changes.
2. **Given** the number of the preview, **When** staff clean, **Then** name, address, email and phone are gone from these orders. Products, amounts, taxes and country are as before.
3. **Given** another number than in the preview, **When** staff clean, **Then** nothing happens.
4. **Given** two staff who clean at the same moment, **When** both send the same number, **Then** only one does it.

### User Story 2 - The shop still works (Priority: P1)

**Independent Test**: give money back for a cleaned order.

**Acceptance Scenarios**:

1. **Given** an order that is pending, not sent or without its invoice, **When** staff clean, **Then** it stays as it is, and the preview counts it as needed.
2. **Given** a cleaned order, **When** money goes back, **Then** the credit note has the buyer of the invoice.

### Edge Cases

- **An old order is paid now**: other modules hear it a moment later. So an order must be finished for one day.
- **Guests, and customers who are still there**: their orders are never touched.
- **Logs and backups**: they are not changed. The guide says so.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Only staff with a permission of its own MUST be able to clean. Nothing cleans by itself.
- **FR-002**: Staff MUST choose the age, from 1 to 100 years. There is no default.
- **FR-003**: A preview MUST show the number of orders, and that invoices and credit notes keep the data.
- **FR-004**: Cleaning MUST need the number of the preview, and do nothing if it is another one now.
- **FR-005**: Cleaning MUST remove name, company, street, city, region, postcode, email and phone from the order, and the facts of its calculation. It MUST NOT change anything else.
- **FR-006**: Invoices and credit notes MUST NOT change.
- **FR-007**: Only orders in the list of deleted customers MUST be cleaned, and none that is still needed. Modules MUST be able to say which.
- **FR-008**: The list MUST show when an order was cleaned, and the change log MUST have each one.
- **FR-009**: A credit note MUST take the buyer from the invoice.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: After all orders of a deleted customer are cleaned, a search of every table finds the name, the email address and the postcode only in invoices.
- **SC-002**: The answer for a cleaned order differs from before only in the email address and the address.
