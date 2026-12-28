# Feature Specification: Invoices and credit notes

**Feature Branch**: `054-invoices`

**Created**: 2026-12-28

**Status**: Written without separate approval. The maintainer asked for this

**Map code**: N1. **Needs**: O4 (calculation record), Y3 (capture and refund)

**Input**: User description: "An invoice never changes, and its numbers have no gaps."

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Every order has an invoice (Priority: P1)

A shop must give an invoice for what it sells. As soon as an order is confirmed, its invoice is there, with the next number. Nobody has to do anything.

**Why this priority**: it is what the spec is for. A gap in the numbers looks like a hidden sale to a tax office.

**Independent Test**: orders with every way to pay, then their invoices.

**Acceptance Scenarios**:

1. **Given** a seller with the prefix `INV-`, **When** three orders are confirmed, **Then** they have the invoices `INV-1`, `INV-2` and `INV-3`, with the lines, the discounts, the shipping, and the tax of each rate.
2. **Given** many orders that are confirmed at once while some attempts fail, **When** all is done, **Then** each order has one invoice, and no number is missing or used twice.
3. **Given** an invoice, **When** the products, prices, taxes or the seller change, or somebody changes the database by hand, **Then** the invoice is as before.
4. **Given** an order that is pending or was cancelled before it was confirmed, **Then** it has no invoice.

---

### User Story 2 - Money that goes back has a credit note (Priority: P1)

Staff refund a part, or cancel an order. The invoice stays, and a credit note takes back what does not count any more.

**Why this priority**: without it, the shop pays tax for money that it does not have.

**Independent Test**: refunds and cancelled orders in every order of events.

**Acceptance Scenarios**:

1. **Given** an invoice, **When** a refund of a part is done, **Then** there is one credit note with this amount, and its tax is split over the rates of the invoice.
2. **Given** an invoice, **When** its order is cancelled, **Then** a credit note takes back all that is left, also if no money was taken.
3. **Given** several credit notes that take back everything, **Then** the net, the tax and the total of each rate add up to the invoice, to the cent.
4. **Given** a refund that is refused, **Then** there is no credit note.

---

### User Story 3 - Staff set the seller, buyers see their documents (Priority: P2)

Staff enter the name, the address and the tax number of the company for each market. Orders from before wait until then, and lose nothing.

**Why this priority**: an invoice without the seller is not valid.

**Independent Test**: orders before the seller is set, then after.

**Acceptance Scenarios**:

1. **Given** a market without a seller, **When** orders are confirmed, **Then** buyers can still buy, and staff see the orders that wait for an invoice.
2. **Given** orders that wait, **When** staff set the seller, **Then** each gets its invoice, the oldest order first.
3. **Given** two markets of one company, **When** both have the same prefix, **Then** they share one row of numbers. A company with another tax number cannot use this prefix.
4. **Given** an order of somebody else, **When** a guest asks for its documents, **Then** the answer is the same as for an order that does not exist.

### Edge Cases

- A refund is done before the invoice is there: the invoice comes first, for everything, and then the credit note.
- The order is cancelled before the invoice is there: there is neither an invoice nor a credit note.
- A prefix that ends with a digit is refused, because `A1` and 2 would look like `A` and 12.
- An order that costs nothing has an invoice. If it is cancelled, there is nothing to take back.
- The shop stops at any moment: no number is lost.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Each confirmed order MUST get exactly one invoice without anybody asking, for its whole total.
- **FR-002**: Each prefix MUST have the numbers 1, 2, 3 and so on, without a gap and without a repetition. A later number MUST NOT have an earlier time.
- **FR-003**: A document MUST NOT change or go away after it is saved. The database itself MUST refuse it.
- **FR-004**: A document MUST have copies of all that it shows: the seller, the buyer, the lines, the discounts, the shipping, and the net and tax of each rate.
- **FR-005**: Each refund that is done MUST have exactly one credit note, unless the invoice is taken back completely already.
- **FR-006**: A cancelled order with an invoice MUST be taken back completely. Credit notes MUST NOT take back more than the invoice, in total and for each rate.
- **FR-007**: Staff MUST be able to set the seller and the prefixes of a market, with a permission of its own. One prefix MUST NOT be used with two tax numbers.
- **FR-008**: Without a seller, buying MUST go on. Staff MUST see the orders that wait, and these MUST get their invoices when the seller is set.
- **FR-009**: Staff with a permission MUST see all documents, and those of an order. Buyers MUST see the documents of their own orders, and no others.
- **FR-010**: The change log MUST have each document once.

### Key Entities

- **Seller**: the company of a market, with its tax number and prefixes.
- **Document**: an invoice, or a credit note that belongs to an invoice.
- **Series**: the last number of a prefix.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: After 300 random orders with refunds and cancellations, while attempts are stopped halfway, no number is missing, and every invoice and its credit notes fit the money.
- **SC-002**: 20 callers who write the same documents at once make each of them once.
- **SC-003**: With a million old documents, the shop writes at least 100 invoices of 20 lines in a second.

## Assumptions

- The invoice comes when the order is confirmed, also for cash on delivery and money that is only held. If less of the held money is taken later, staff correct this elsewhere.
- A document is data. The storefront shows it. PDF files, the formats of tax offices, and sending it by email come later.
- What a refund is for is not known, so its credit note has no lines. It has the rates of the invoice in proportion to what is left.
- Numbers begin with 1. A shop that comes from another system takes a new prefix.
- Every confirmed order without an invoice gets one, also those from before this module.
- There is no tax number of the buyer yet, because orders do not have one.
