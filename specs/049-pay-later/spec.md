# Feature Specification: Pay later

**Feature Branch**: `049-pay-later`

**Created**: 2026-12-28

**Status**: Written without separate approval. The maintainer asked for this

**Map code**: Y4. **Needs**: O2 (finish an order), O3 (recover stuck orders)

**Input**: User description: "What is the order status if a buyer selects COD or bank transfer?"

## User Scenarios & Testing *(mandatory)*

Many buyers pay without a card: in cash at the door (COD, cash on delivery), or with a bank transfer. No company tells the shop that the money is there, so
staff do. An order is **confirmed** when the shop can ship it. That is not the same as paid: with COD, the shop ships first.

### User Story 1 - Cash on delivery (Priority: P1)

A buyer orders and pays at the door. The shop can ship at once. When the money is there, staff mark it.

**Why this priority**: in many countries, most buyers pay like this.

**Independent Test**: an order with COD, then the money.

**Acceptance Scenarios**:

1. **Given** a market with COD, **When** a buyer orders, **Then** the order is confirmed at once, and its payment is "to collect".
2. **Given** such an order, **When** staff mark the money as received, **Then** the payment is received, and the order stays confirmed.
3. **Given** a cart with something that nobody brings to the door, such as a gift card, **When** the buyer chooses COD, **Then** there is no order, and the answer says why.

---

### User Story 2 - Bank transfer (Priority: P1)

A buyer orders and gets the bank details. The goods are reserved until the money is there, or the time is over.

**Why this priority**: it is common for large orders, and between companies.

**Independent Test**: an order with a transfer, then the money, or the end of the time.

**Acceptance Scenarios**:

1. **Given** a market with bank transfer, **When** a buyer orders, **Then** the order is pending, and the buyer sees the bank details, the amount and the last day.
2. **Given** such an order, **When** staff mark the money as received, **Then** the order is confirmed.
3. **Given** such an order without money, **When** its time is over, **Then** it is cancelled, and its stock and codes are free again.
4. **Given** staff who mark the money at the moment when the time is over, **When** both happen at once, **Then** either the order is confirmed, or staff learn that it is too late. Never both, and never neither.

---

### User Story 3 - See who has not paid (Priority: P2)

A staff member sees all orders that wait for money, the oldest first, and compares them with the bank account.

**Why this priority**: without the list, nobody finds the order for a transfer.

**Independent Test**: orders of all kinds, then the list.

**Acceptance Scenarios**:

1. **Given** orders with a card, COD and a transfer, **When** staff read the list, **Then** it has the ones with COD and a transfer that are not paid.
2. **Given** a transfer within its time, **When** staff read the stuck orders, **Then** it is not there.

### Edge Cases

- The money comes too late: the order is cancelled already. Staff send the money back, or the buyer orders again.
- Another amount than expected: it cannot be marked as received.
- The shop changes its bank account: older orders keep what the buyer has seen.
- An order that costs nothing needs no way to pay.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: A market MUST be able to offer COD and bank transfer next to other methods, with a text for buyers. A bank transfer MUST have one.
- **FR-002**: An order with COD MUST be confirmed at once, and its payment MUST be shown as not paid.
- **FR-003**: COD MUST be refused if anything in the cart is not shipped.
- **FR-004**: An order with a bank transfer MUST stay pending with its goods reserved, until the money is received or its time is over.
- **FR-005**: The time MUST be 7 days, and each market MUST be able to choose 1 to 90 days.
- **FR-006**: Staff with a permission of its own MUST be able to mark a payment as received, once, with its exact amount. The audit record MUST say who it was.
- **FR-007**: A payment MUST end either as received or as not paid, whatever happens at the same moment, and its order MUST follow it.
- **FR-008**: Buyers MUST see how, how much and until when they pay, for their own orders only.
- **FR-009**: Staff MUST see all orders that wait for money.
- **FR-010**: A transfer within its time MUST NOT count as a stuck order.

### Key Entities

- **Payment method**: also has a text for buyers, and a number of days for a transfer.
- **Payment**: also has the states "to collect" and "received", and the end of its time.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: In 200 transfers with staff, buyers and the end of the time at the same moment, every payment has one result, and every order fits it.
- **SC-002**: Placing an order with COD takes less than 150 ms in 99 of 100 cases, as with a card.

## Assumptions

- Staff compare the bank account by hand. Reading it with a program comes later, as a module.
- A parcel that nobody accepts comes back. Cancelling a confirmed order is O5, "Cancel an order".
- A fee for COD, and a limit for its amount, come when somebody needs them.
- More than one payment for an order, such as a part first, comes later.
