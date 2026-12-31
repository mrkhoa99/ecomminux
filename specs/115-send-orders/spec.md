# Feature Specification: Send and cancel orders in the admin

**Created**: 2026-12-31

**Status**: Building

**Map code**: W7. **Needs**: W6 (orders in the admin), O5 (cancel), O6 (parcels), N1 (invoices)

**Input**: "Do the tidying first, then write and build W7": staff send an order, whole or in parcels, cancel it, and see its invoices and credit notes. The API can do all of this. Only the pages are missing.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Send an order (Priority: P1)

**Independent Test**: an order with two products, sent in two parcels.

**Acceptance Scenarios**:

1. **Given** confirmed orders, **When** staff open "To send", **Then** they see only those with something left to send, the oldest first.
2. **Given** an order, **When** staff send a part of it, **Then** the parcel is on the page of the order, and the rest is still to send.
3. **Given** more pieces than the order holds, **When** staff send them, **Then** the problem is at this line, nothing was sent, and what was written stays.
4. **Given** a parcel with a wrong number, **When** staff correct it, **Then** the page shows the new one.
5. **Given** a parcel that has come back, **When** staff mark it, **Then** they say whether its goods are on the shelf again.

### User Story 2 - Cancel an order (Priority: P1)

**Independent Test**: an order that is paid, and one with a parcel on its way.

**Acceptance Scenarios**:

1. **Given** an order that is not cancelled, **When** staff cancel it, **Then** they are asked for a reason first, and read afterwards what happens with the money.
2. **Given** a parcel on its way, **When** staff cancel the order, **Then** the page says why this is refused.

### User Story 3 - Read invoices and credit notes (Priority: P2)

**Independent Test**: a confirmed order, then cancelled.

**Acceptance Scenarios**:

1. **Given** a confirmed order, **When** staff open it, **Then** they see its invoice, and can open and print it.
2. **Given** a cancelled order that had an invoice, **When** staff open it, **Then** they see the credit note too, and which invoice it takes back.

### Edge Cases

- **The answer is lost** after a parcel was sent: sending the same again does not send a second one.
- **Goods at several locations**: each location has its own parcel.
- **An order with nothing to send**, such as gift cards: the page says so.
- **No invoice yet**: the page says when it comes.
- **Money that cannot go back by itself**: the page says that staff must give it back.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Parcels, invoices and cancelling MUST be parts of the modules `fulfilment`, `invoicing` and `sales`, in the places of W6.
- **FR-002**: Each part and button MUST need the permission of its request: `fulfilment.view`, `fulfilment.send`, `sales.cancel`, `invoicing.view`.
- **FR-003**: Cancelling, and marking a parcel as back, MUST be asked before, because nobody can undo them.
- **FR-004**: After each change, the page MUST show the order as it is now, without loading it again by hand.
- **FR-005**: No amount may be calculated in the admin. A document MUST be shown with the amounts of the shop.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: Staff send a whole order with two clicks from its page, without typing.
- **SC-002**: `npm run look` measures no problem on the new pages.

## Assumptions

- Who sends orders also has `sales.view`, because names of products and the address come from the order.
- Names of locations need `inventory.view`. Without it, their number is shown.
- Refunds of a part, and taking money by hand, get their own spec. There are no PDF files: the browser prints the page.
