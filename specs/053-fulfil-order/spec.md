# Feature Specification: Fulfil an order

**Feature Branch**: `053-fulfil-order`

**Created**: 2026-12-28

**Status**: Written without separate approval. The maintainer asked for this

**Map code**: O6. **Needs**: O2 (finish an order), O5 (cancel an order), Y3 (capture and refund)

**Input**: User description: "Staff can ship an order in several parcels."

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Send parcels (Priority: P1)

A buyer has ordered three shirts and a mug. The mug is in another warehouse, so staff send two parcels. The stock follows, and held money is taken before the first
parcel leaves.

**Why this priority**: it is what a shop does all day.

**Independent Test**: orders with one and several parcels, and many people at once.

**Acceptance Scenarios**:

1. **Given** a confirmed order, **When** staff send a part and later the rest, **Then** there are two parcels, and the level and the reservation go down by exactly these pieces.
2. **Given** an order, **When** staff send more than it still holds there, **Then** it is refused, and nothing changes.
3. **Given** 20 people who send the same piece at the same moment, **When** all send it, **Then** it leaves once.
4. **Given** an order whose money is only held, **When** staff send its first parcel, **Then** the money is taken first. If the provider refuses or does not answer, there is no parcel.
5. **Given** an order that is pending or cancelled, **When** staff send a parcel, **Then** it is refused.

---

### User Story 2 - Know what to send, and where it is (Priority: P1)

Staff see which orders still have something to send. Buyers see their parcels and how to follow them.

**Why this priority**: without the list, orders are forgotten. Without the number of the parcel, buyers call.

**Independent Test**: orders in each state, then the list, and the parcels as staff, as the buyer and as somebody else.

**Acceptance Scenarios**:

1. **Given** confirmed, pending, cancelled and completely sent orders, **When** staff read the list, **Then** it has only confirmed orders with something left to send, the oldest first.
2. **Given** a parcel with a wrong number, **When** staff correct it, **Then** the buyer sees the new one.
3. **Given** an own order, **When** the buyer reads its parcels, **Then** they show what is in them and how to follow them. For an order of somebody else, the answer is the same as for one that does not exist.

---

### User Story 3 - A parcel comes back (Priority: P2)

Nobody accepts a parcel that is paid at the door. It comes back. Staff put the goods on the shelf and cancel the order.

**Why this priority**: until now, staff could cancel an order whose goods were on their way, and give the money back too.

**Independent Test**: cancel before a parcel, while it is away, and after it is back.

**Acceptance Scenarios**:

1. **Given** an order with a parcel that has left, **When** staff cancel it, **Then** it is refused.
2. **Given** a parcel that has left, **When** staff mark it as back, **Then** its goods are on the shelf again, once. If they are damaged, staff can leave them out.
3. **Given** an order whose parcels are all back, **When** staff cancel it, **Then** it is cancelled, and the money goes back.

### Edge Cases

- One person sends a parcel while another cancels the order: only one of them succeeds.
- An order with only gift cards has nothing to send, and is never in the list.
- The shelf has fewer pieces than the order holds: it is refused. Staff correct the level first.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Staff with a permission of its own MUST be able to send any pieces that a confirmed order still holds at a location, in as many parcels as they need.
- **FR-002**: A parcel, the level and the reservation MUST be saved together or not at all. No piece may leave twice.
- **FR-003**: Money that is only held MUST be taken before the first parcel is saved. Without it, there MUST NOT be a parcel.
- **FR-004**: Staff MUST be able to enter and correct who brings a parcel, and its number.
- **FR-005**: Staff MUST see all confirmed orders that still have something to send, the oldest first, and for each order its parcels and what is left.
- **FR-006**: Buyers MUST see the parcels of their own orders only.
- **FR-007**: An order MUST NOT be cancelled while one of its parcels is away.
- **FR-008**: Staff MUST be able to mark a parcel as back, once, with or without its goods on the shelf.
- **FR-009**: Each parcel that is sent or comes back MUST be in the change log once.

### Key Entities

- **Parcel**: some pieces of one order that have left one location together. It is on its way (`sent`) or back (`returned`).

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: After 500 random orders that are sent, returned and cancelled by several people at once, every piece is on the shelf, reserved or in a parcel, exactly once.
- **SC-002**: Of 20 people who send the same piece at once, exactly one succeeds.
- **SC-003**: Sending a parcel with 20 lines takes less than 50 ms in 99 of 100 cases, without the provider.

## Assumptions

- All held money is taken with the first parcel, because many companies allow only one capture. Staff can take a part before.
- Buyers still cannot cancel a confirmed order. The shop knows now what has left, but not what somebody is packing at this moment.
- A parcel that came back is not sent again. The buyer orders again. Sending back single goods, labels and prices of companies come later.
- Whether a parcel has arrived is not known. Emails come later.
- Most of the work is in the new module `fulfilment`. `sales` and `payment` only get what it needs.
