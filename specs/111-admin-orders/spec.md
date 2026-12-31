# Feature Specification: Orders in the admin

**Feature Branch**: `114-admin-orders`

**Created**: 2026-12-31

**Status**: Building

**Map code**: W6. **Needs**: W1, W2, O10 (find orders and their sums)

**Input**: "Yes, write the orders spec and start building it." Staff find and read orders. Sending, cancelling, refunds and invoices get their own specs.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Find an order (Priority: P1)

**Independent Test**: a shop with orders of several people and states.

**Acceptance Scenarios**:

1. **Given** many orders, **When** staff open the page, **Then** they see the newest first, with number, time, person, state and total, and can load more.
2. **Given** a number or an email address, **When** staff look for it, **Then** they see the orders with it. The filters are in the address of the page.
3. **Given** chosen days, **When** staff look at the list, **Then** they see how many confirmed orders there are and their sum for each currency, as the shop has added them up.

### User Story 2 - Read an order (Priority: P1)

**Independent Test**: an order with options, a discount, shipping and tax.

**Acceptance Scenarios**:

1. **Given** an order, **When** staff open it, **Then** they see its state, lines, all amounts, the address and the times in the time zone of the order.
2. **Given** a person who may see payments, **When** they open an order, **Then** they see how it is paid. Without this permission, they do not.

### Edge Cases

- **An order that does not exist**: the page says so.
- **A cancelled order**: the reason is shown in words.
- **An order without shipping**: it says that nothing is sent.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The list MUST have the filters of O10, with one click for today, this week and this month.
- **FR-002**: No page may add up money itself. All sums MUST come from the API.
- **FR-003**: Both pages MUST need `sales.view`, and change nothing.
- **FR-004**: Other modules MUST be able to add columns, filters, panels and buttons. The payment MUST be such a panel of the module `payment`.
- **FR-005**: Times MUST be in the time zone of the order.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: `npm run look` measures no problem on both pages.

## Assumptions

- "Today" is the day in the time zone of the channel `default`, because an order has the day of its shop. If this channel is closed, it is the day on the computer.
