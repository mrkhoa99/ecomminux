# Feature Specification: Recover stuck orders

**Feature Branch**: `047-recover-orders`

**Created**: 2026-12-28

**Status**: Written without separate approval. The maintainer asked for this

**Map code**: O3. **Needs**: O2 (finish an order), F8 (background worker)

**Input**: User description: "A crash at any point ends in a correct order."

## User Scenarios & Testing *(mandatory)*

The shop finishes an order by itself when its payment has a result. But it gives up some time after a failure that does not pass. The order is then
pending for ever: its goods cannot be sold, and perhaps the buyer has paid. Now the shop keeps looking, and staff can see such orders.

### User Story 1 - The shop recovers by itself (Priority: P1)

Something was broken for hours or days. After the repair, every order gets the result of its payment, without staff.

**Why this priority**: a buyer who has paid must get the goods, also if nobody notices the problem.

**Independent Test**: orders whose normal jobs are gone, and a provider that does not answer for a long time.

**Acceptance Scenarios**:

1. **Given** a pending order that nobody works on any more, **When** an hour has passed, **Then** the shop asks for its payment and finishes it.
2. **Given** a provider that does not answer for days, **When** it answers again, **Then** the order gets the right result.
3. **Given** an order that is finished, **When** the shop looks at it again, **Then** the provider is not asked, and the shop stops looking.
4. **Given** pending orders from before this version, **When** the worker starts, **Then** the shop looks at them too.

---

### User Story 2 - Staff see stuck orders (Priority: P2)

A staff member sees which orders are pending for more than an hour, what is known about each payment, and can try one again at once.

**Why this priority**: some problems need a person, such as a mistake in a payment module.

**Independent Test**: a stuck order in the list, and a try before and after the repair.

**Acceptance Scenarios**:

1. **Given** a stuck order, **When** staff read the list, **Then** it is there with its payment, the oldest first.
2. **Given** a stuck order after a repair, **When** staff try it again, **Then** it is finished, and is no longer in the list.
3. **Given** a person without the permission, **When** they try, **Then** it is refused, and the provider is not asked.

---

### User Story 3 - A crash at any point (Priority: P1)

The programs of the shop are killed again and again while people order.

**Why this priority**: it is what the spec is for.

**Independent Test**: real programs that are killed.

**Acceptance Scenarios**:

1. **Given** many buyers, **When** programs are killed at any moment, **Then** in the end each order has the result of its payment, and stock is exact.

### Edge Cases

- The buyer never confirms at the bank: the order is pending until the provider says no.
- The module of the provider was removed: the order stays in the list.
- An order that costs nothing is never pending.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The shop MUST look at each pending order after an hour, and then about every hour, for at least 30 days.
- **FR-002**: Looking MUST ask for the payment, and finish the order with a final result.
- **FR-003**: Without a final result, the order MUST stay pending. The shop MUST NOT guess, however old the order is.
- **FR-004**: The shop MUST stop looking when the order is finished, without asking the provider.
- **FR-005**: Pending orders from before this version MUST be looked at too.
- **FR-006**: Staff MUST be able to list orders that are pending for more than an hour, the oldest first, with their payments.
- **FR-007**: Staff MUST be able to try one again at once. This MUST need its own permission.

### Key Entities

- **Stuck order**: a pending order that is older than an hour.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: After 300 orders while real programs are killed at least 20 times, each order has the result of its payment, no buyer has two orders for one request, and stock is exact.

## Assumptions

- Staff cannot set a result by hand. If a payment can never get one, cancelling is O5.
- Messages to staff come later. Until then, the list and the log show the problem.
