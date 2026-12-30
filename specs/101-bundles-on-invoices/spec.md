# Feature Specification: Bundles on invoices

**Feature Branch**: `101-bundles-on-invoices`

**Created**: 2026-12-30

**Status**: Draft. To be built later

**Map code**: N2. **Needs**: O8, N1 (invoices and credit notes)

**Input**: "I think we can build the bundle product later. For now, please create specs for it, following the Magento bundle product." This spec shows the bundle and its parts on the documents, in the module `invoicing`.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - The invoice shows what was bought (Priority: P1)

A buyer must see the set, what was in it, and the right tax.

**Independent Test**: order both kinds of bundle, and read the invoices.

**Acceptance Scenarios**:

1. **Given** the bundle's own price, **When** the invoice is written, **Then** it has the bundle with price and tax, and the parts only with name and pieces.
2. **Given** a price from the parts, **When** the invoice is written, **Then** each part has its price and tax, and the bundle is their heading without an amount of its own.
3. **Given** a book and a toy with different rates, **When** the invoice is written, **Then** the net and the tax of each rate are right.

### User Story 2 - Money goes back (Priority: P2)

Staff refund an order with a bundle.

**Independent Test**: cancel one order, and refund a part of another.

**Acceptance Scenarios**:

1. **Given** a cancelled order, **When** the credit note is written, **Then** it has the same lines and parts as the invoice.
2. **Given** a refund of a part of the money, **When** the credit note is written, **Then** it has the rates in proportion, as in N1.

### Edge Cases

- **A part that costs nothing**: is shown with zero, so that the buyer sees that it belongs to the set.
- **Invoices from before**: do not change.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: An invoice MUST have copies of the bundle and its parts, from the order and not from the catalog.
- **FR-002**: Each amount MUST be on the document once: at the bundle if it has its own price, and otherwise at the parts.
- **FR-003**: The net and tax of each rate MUST include bundles, and MUST add up exactly to the total of the order.
- **FR-004**: The credit note of a cancelled order MUST have the lines and parts of its invoice.
- **FR-005**: A document MUST say which part belongs to which bundle, so that each program can show it.
- **FR-006**: Documents from before MUST stay as they are, and MUST still be readable.

### Key Entities

- **Document line**: can now have parts.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: In 300 random orders with bundles, refunds and cancellations, every invoice and its credit notes fit the money, in total and for each rate.

## Assumptions

- Magento lets staff invoice and refund single parts. Here, each order has one invoice for its whole total (N1), so a choice of lines for refunds comes later, for all products.
