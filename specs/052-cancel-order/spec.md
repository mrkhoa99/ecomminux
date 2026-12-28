# Feature Specification: Cancel an order

**Feature Branch**: `052-cancel-order`

**Created**: 2026-12-28

**Status**: Written without separate approval. The maintainer asked for this

**Map code**: O5. **Needs**: Y3 (capture and refund)

**Input**: User description: "Cancelling returns stock and money correctly."

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Staff cancel an order (Priority: P1)

A shirt is damaged, or the buyer calls. Staff cancel the order with a reason. Its goods and codes are free at once, and the money goes back.

**Why this priority**: every shop needs it. Without it, staff must refund by hand, and the goods stay reserved for ever.

**Independent Test**: an order for each way to pay, cancelled at each moment.

**Acceptance Scenarios**:

1. **Given** a confirmed order that is paid, **When** staff cancel it, **Then** its goods and codes are free, and the buyer gets everything back that was not refunded before.
2. **Given** a confirmed order whose money is only held, **When** staff cancel it, **Then** the money is let go, and nothing is taken.
3. **Given** an order that is paid at the door, **When** staff cancel it, **Then** nobody waits for its money any more.
4. **Given** 20 people who cancel one order at the same moment, **When** all send it, **Then** goods, codes and money go back once.
5. **Given** a cancelled order, **When** staff cancel it again, **Then** it is refused, and nothing changes.

---

### User Story 2 - A buyer cancels (Priority: P2)

A buyer has chosen a bank transfer, and does not want the goods any more. The buyer cancels the order, and does not have to call.

**Why this priority**: the goods are free days earlier.

**Independent Test**: own orders that are pending and confirmed, and orders of others.

**Acceptance Scenarios**:

1. **Given** an own order that is pending, **When** the buyer cancels it, **Then** it is cancelled, and its goods and codes are free.
2. **Given** an own order that is confirmed, **When** the buyer cancels it, **Then** it is refused, because a parcel may be on its way.
3. **Given** an order of somebody else, **When** a guest cancels it, **Then** the answer is the same as for an order that does not exist.
4. **Given** a card payment without a result, **When** the buyer cancels, **Then** the order is cancelled at once, and if the money is taken after all, it goes back by itself.

---

### User Story 3 - No money is forgotten (Priority: P1)

Some money cannot go back by itself: a bank transfer, a provider that cannot refund, or a refund that was refused. Staff see all of it in one list.

**Why this priority**: the buyer has no goods, and the shop has the money.

**Independent Test**: a cancelled order for each of these cases, then the list.

**Acceptance Scenarios**:

1. **Given** a cancelled order whose transfer was received, **When** staff read the list, **Then** it is there until they have entered the whole refund.
2. **Given** a cancelled order whose refund is refused, **When** staff read the list, **Then** it is there, and they can refund again.
3. **Given** a cancelled order whose money went back, **When** staff read the list, **Then** it is not there.

### Edge Cases

- Staff take held money at the moment when somebody cancels: if it is taken, it is refunded.
- A part was refunded before: only the rest goes back.
- An order that costs nothing has no money to give back.
- The transfer arrives after the order was cancelled: staff cannot mark it as received. They send it back.
- The shop stops at any moment: everything goes on afterwards.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Staff with a permission of its own MUST be able to cancel an order that is pending or confirmed, with one of the given reasons.
- **FR-002**: The state of the order, its goods, its codes and the start of the refund MUST be saved together or not at all.
- **FR-003**: Money that was taken MUST go back, without what was refunded before. Money that is only held MUST be let go.
- **FR-004**: If the payment has no result yet, the order MUST be cancelled at once. If money is taken or held later, it MUST go back without anybody asking.
- **FR-005**: After an order is cancelled, the shop MUST NOT send its payment to a provider for the first time, take its held money, or mark it as received.
- **FR-006**: Buyers MUST be able to cancel their own orders while they are pending, and no others.
- **FR-007**: An order MUST be cancelled at most once, also at the same moment. A cancelled order MUST NOT change again.
- **FR-008**: Staff MUST see all payments of cancelled orders whose money is not back yet, with the amounts, the oldest first.
- **FR-009**: The answer MUST say what happens with the money: nothing, it goes back by itself, staff must send it back, or it is not known yet.
- **FR-010**: The change log MUST have each cancelled order once.

### Key Entities

- **Order**: can now go from confirmed to cancelled. The reason says who has cancelled it and why.
- **Payment**: knows whether the shop does not want its money any more, and whether some of it must still go back.
- **Move**: can also let held money go (release).

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: In 1,000 random orders that are paid, captured, refunded and cancelled, with lost requests and lost answers, the shop keeps no money of a cancelled order, and stock and codes are exact.
- **SC-002**: While 20 callers cancel each order at once, everything goes back once.
- **SC-003**: Cancelling an order with 20 lines takes less than 50 ms in 99 of 100 cases, with a million old orders.

## Assumptions

- The whole order is cancelled. Taking single lines out comes later.
- The shop does not know yet what was shipped. So buyers cannot cancel a confirmed order, and staff look first. O6 (fulfil an order) adds this.
- Everything goes back, also the costs of shipping. A fee for cancelling comes when somebody needs it.
- If a part of held money was taken, the rest is not let go separately, as in Y3.
- A cancelled order is not opened again. Emails and credit notes come later.
- The work is in `sales` and `payment`, as in Y4, because Y3 has left letting held money go to this spec.
