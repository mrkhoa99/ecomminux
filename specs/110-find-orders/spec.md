# Feature Specification: Find orders and their sums

**Feature Branch**: `114-admin-orders`

**Created**: 2026-12-31

**Status**: Building

**Map code**: O10. **Needs**: O1 (place an order), C16 (time zones)

**Input**: "Yes, write the orders spec and start building it." The pages for orders in the admin (W6) need filters. Staff also want to ask about the orders of today, this week and this month,
so the shop must give the sums. Nobody else should add up money, and above all no AI model. "Our agent will be able to get the live data and generate the reports automatically, not hard code."
So this is not a fixed report, but one question that staff, pages and agents can ask in many ways.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Find orders (Priority: P1)

Somebody calls and gives a number or an email address. Or staff want all orders of one day that are not paid.

**Independent Test**: orders of several people, days and states.

**Acceptance Scenarios**:

1. **Given** orders in all states, **When** staff ask for one state, **Then** they get only those, the newest first, also on the next pages.
2. **Given** a number as people type it, or an email address with other capital letters, **When** staff look for it, **Then** they get exactly the orders with it.
3. **Given** an order at 23:30 UTC in a shop in Paris, **When** staff ask for the next day, **Then** they get it, because it was that day in Paris.

### User Story 2 - Sums of a time (Priority: P1)

**Independent Test**: orders with known amounts, compared with sums made by hand.

**Acceptance Scenarios**:

1. **Given** orders of several days, **When** staff ask for the sums of a time without a group, **Then** they get how many orders there are and what they cost.
2. **Given** the same orders, **When** staff group them by the week and the product, **Then** they get a line for each product of each week, with its pieces, orders and money.
3. **Given** orders in two currencies, **When** staff ask for sums, **Then** each currency has its own lines, and they are never added up.

### Edge Cases

- **A time without orders**: empty lists, and not an error.
- **An order from before the time zone was saved**: the time zone that its channel has now, as when it is shown.
- **More lines than asked for**: the answer says so.
- **The end before the beginning, or more than 366 days**: refused with the name of the field.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The list of orders MUST have filters for the state, the first day, the last day, and for a number or an email address. They MUST work together, with `guest`, and with pages.
- **FR-002**: A day MUST be the local day of the order, the one that it shows.
- **FR-003**: The sums MUST be of a chosen time, and can be grouped by one or two of: day, week, month, state, channel, country, guest and product. Each line has the currency, the number of orders and the money, and with a product also its name and pieces.
- **FR-004**: The sums MUST come from the orders of now, and from the same ones as the list with the same days and state. Without a state, only confirmed orders count.
- **FR-005**: Both MUST need the permission `sales.view`. The sums MUST NOT have personal data.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: With 1,000,000 orders, a page of the list and the sums of a month with 80,000 orders come in less than 500 ms.

## Assumptions

- Money that was given back is not subtracted. Refunds belong to the payments, and the answer says so in its description.
- A week begins on Monday.
- What a product has sold for is after discounts, and with or without tax as in its order.
