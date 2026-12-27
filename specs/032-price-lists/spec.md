# Feature Specification: Price lists

**Feature Branch**: `032-price-lists`

**Created**: 2026-12-27

**Status**: Written without separate approval. The maintainer asked for this, and for the split from P5

**Map code**: P2. **Needs**: P1 (base prices)

**Input**: User description: "A quantity or date can have its own price."

## User Scenarios & Testing *(mandatory)*

A **price list** is a set of prices for one market, next to its base prices. It can count from a day on, until a day, and from a quantity on. A sale is
a price list with two days. Prices for larger quantities are a price list without an end.

**The lowest price counts.** Of the base price and all prices of lists that count at this moment and for this quantity, the buyer pays the lowest. There is no order of
importance that staff must know. A list can therefore make a variant cheaper, but never dearer.

### User Story 1 - Cheaper from a quantity on (Priority: P1)

A staff member sells mugs for EUR 9.00, from 10 pieces on for EUR 8.00, and from 100 on for EUR 6.50.

**Why this priority**: it is the usual way to sell to companies, and it needs no dates.

**Independent Test**: set prices for quantities, and ask for the price of 9, 10 and 100 pieces.

**Acceptance Scenarios**:

1. **Given** these prices, **When** somebody asks for the price of one piece of 9, 10, 99 and 100, **Then** the answers are EUR 9.00, 8.00, 8.00 and 6.50, and name the list.
2. **Given** a list with a price above the base price, **When** somebody asks, **Then** the base price counts.
3. **Given** a request with mistakes, or with prices that somebody else has changed since, **When** it is sent, **Then** nothing is saved, as for base prices.

---

### User Story 2 - A sale from Friday to Sunday (Priority: P1)

A staff member prepares the prices of a sale on Tuesday. They count from Friday 00:00 until Monday 00:00, without anybody at the computer.

**Why this priority**: nobody wants to change 500 prices at midnight.

**Independent Test**: prepare a sale, and ask for the price before, during and after it.

**Acceptance Scenarios**:

1. **Given** a sale in the future, **When** somebody asks for the price of a moment before, at the start, just before the end and at the end, **Then** the sale price counts from the start on, and not at the end any more.
2. **Given** a list without a start, **When** somebody asks, **Then** its prices do not count. It is a draft.
3. **Given** a running sale, **When** staff set its end to an earlier time, **Then** it ends then, or at once if that time is over.
4. **Given** two sales at the same time, **When** somebody asks, **Then** the lower price counts.

---

### User Story 3 - The former price (Priority: P2)

A shopper sees "EUR 7.00, before EUR 9.00". In the European Union, the second number must be the lowest price of the last 30 days before the sale.

**Why this priority**: the sale works without it, but a shop in the European Union may not announce a reduction with another number.

**Independent Test**: change prices over some months, start a sale, and compare the former price with a calculation by hand.

**Acceptance Scenarios**:

1. **Given** a variant that cost EUR 9.00 for a year, **When** a sale with EUR 7.00 begins, **Then** its former price is EUR 9.00.
2. **Given** a base price that was raised from EUR 8.00 to 9.00 ten days before the sale, **When** the sale begins, **Then** the former price is EUR 8.00.
3. **Given** another sale with EUR 7.50 that ended 20 days before, **When** the new one begins, **Then** the former price is EUR 7.50. If it ended 40 days before, it does not count.
4. **Given** a variant without a lower former price, or a price that counts only from a larger quantity on, **When** somebody asks, **Then** there is no former price.

### Edge Cases

- A variant has a price only in a list, and no base price: it can be bought while that price counts.
- A price is added to a running sale: for this variant, the sale begins at that moment.
- The price in a running sale is lowered again: the former price is the lowest before this change, so it can be the first sale price. This is the strict reading of the law.
- The same list is used again next year: its old period still counts for former prices.
- A price or list is changed often within a second: the order of the changes is kept.
- The end is before the start: refused.
- A running sale gets another end: it goes on, and the former price stays the same.
- The start of a running list cannot move to another time in the past, because that would change what has been. Staff can make it a draft, or let it start again later.
- A list that is not running gets a start in the past: it begins now.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Staff MUST be able to add a price list to a market, and to change its name, start and end. A list without a start is a draft.
- **FR-002**: Staff MUST be able to set and remove 1 to 1,000 prices of a list in one request, fully or not at all. Each has a variant and a quantity from 1 to 1,000,000, from which on it counts.
- **FR-003**: The rules for a base price MUST also count for prices of lists: the currency, the limits, and no change that the caller has not seen.
- **FR-004**: The price at a moment and for a quantity MUST be the lowest of those that count. A list counts from its start on, until before its end.
- **FR-005**: The answer MUST name the list that the price comes from, or say that it is the base price.
- **FR-006**: If the price comes from a list and counts from one piece on, the answer MUST have the former price: the lowest price for one piece in the 30 days before this price began to count. It MUST be missing if it is not higher than the price.
- **FR-007**: The former price MUST be right after any change of base prices, lists and periods. A change MUST NOT alter what counted before it.
- **FR-008**: Staff MUST be able to ask for the price of a variant now or at a later moment, and other modules for the prices of several variants and quantities.
- **FR-009**: Staff MUST be able to read all lists and the prices of a list.
- **FR-010**: The permissions MUST be those for base prices. Every changed list and price MUST be in the change log.

### Key Entities

- **Price list**: a name, a market, a start and an end.
- **List price**: a unit price for a variant in a list, from a quantity on.
- **Past price**: what a variant cost, and from when until when. It never changes.
- **Former price**: the lowest price of the last 30 days before a reduction.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: After random changes over many months, not one of at least 10,000 prices and former prices differs from a simple calculation from the list of all changes.
- **SC-002**: The prices and former prices of 100 variants are there within 20 ms in 99 of 100 cases, in a shop with 100,000 variants and 20 lists.
- **SC-003**: The period of a list with 100,000 prices is changed within 10 seconds.
- **SC-004**: While 10 callers change the same list, no accepted change is lost, and nobody waits for each other in a circle.

## Assumptions

- **Prices for customer groups** are P5, because customers do not exist yet.
- Percentages, coupons and "buy 2, get 1" are promotions (M1). A price list has fixed prices.
- P3 calculates the price of a cart line with all reasons. This spec tells it which prices count.
- Lists are not deleted, because their past counts. Staff can end a list or make it a draft.
- Times are in UTC. The admin can show them in the time of the shop.
- Past prices are kept without a limit. They are small, and a law or a customer may ask for them.
- Loading the prices of a list from a file comes when a merchant needs it. 1,000 prices in one request are enough for most sales.
- Prices from before this spec was installed are only known from that moment on.
