# Feature Specification: Time zones for markets and channels

**Feature Branch**: `090-time-zones`

**Created**: 2026-12-30

**Status**: Built. Written without separate approval

**Map code**: C16. **Needs**: C17 (channels by their code), O2 (orders), N1 (invoices)

**Input**: One function for every time that a user sees, such as the date of an order or an invoice. Each order stores its time zone. What daily jobs need is a spec of its own (C19).

## User Scenarios & Testing *(mandatory)*

### User Story 1 - The right date (Priority: P1)

A customer who orders at 0:30 sees the date of this day on the order, the parcel and the download, and staff see the same.

**Independent Test**: order in a channel in Tokyo at 15:30 UTC, and read the order as the customer and as staff.

**Acceptance Scenarios**:

1. **Given** a channel in Tokyo, **When** somebody orders at 15:30 UTC on 30 December, **Then** everybody sees 0:30 on 31 December.
2. **Given** a market in Paris, **When** an invoice is written, **Then** its date is that of Paris.
3. **Given** a clock that changes in spring and autumn, **When** a time is shown, **Then** it has the offset of that moment.

### User Story 2 - Dates that stay (Priority: P1)

The shop changes a time zone, and old orders and documents keep their dates.

**Independent Test**: change everything that can change, and compare the order and its documents with before.

**Acceptance Scenarios**:

1. **Given** an order with an invoice, a parcel and a download, **When** the time zones change, **Then** all of them are as before.
2. **Given** the same, **When** the product gets another name, SKU and price, and the customer another name and address, **Then** all of them are as before.

### User Story 3 - Set the time zone (Priority: P2)

Staff set the time zone of a market, and another one for a channel.

**Acceptance Scenarios**:

1. **Given** a channel without its own, **When** the market has one, **Then** the channel has it too.
2. **Given** a name that does not exist, **When** staff send it, **Then** it is refused.

### Edge Cases

- **An order from before**: it shows the time zone that its channel has now. No guess is saved.
- **An invoice, credit note or payment from before**: it shows UTC, as until now.
- **A small container without a list of time zones**: the list is in the program.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Staff MUST be able to set the time zone of a market, which is UTC at first, and one for a channel.
- **FR-002**: One function MUST make every time that a customer sees, and all modules MUST use it.
- **FR-003**: Answers MUST keep the time in UTC, and have the local one and the time zone next to it.
- **FR-004**: An order MUST save the time zone of its channel when it is placed. Its parcels, downloads and payment MUST use it.
- **FR-005**: An invoice or credit note MUST save the time zone of its market when it is written.
- **FR-006**: A later change of a time zone, a product or a customer MUST NOT change an order or its documents.
- **FR-007**: A time zone MUST be a name that both the program and the database know.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: The same moment has the same date for the customer and for staff.
- **SC-002**: After all changes of story 2, no field of an order, invoice, parcel or download is different.
