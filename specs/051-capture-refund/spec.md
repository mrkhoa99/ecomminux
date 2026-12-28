# Feature Specification: Capture and refund

**Feature Branch**: `051-capture-refund`

**Created**: 2026-12-28

**Status**: Written without separate approval. The maintainer asked for this

**Map code**: Y3. **Needs**: Y1 (payment providers), O2 (finish an order)

**Input**: User description: "Staff can refund part of a payment, never more than was paid."

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Give money back (Priority: P1)

A buyer sends one of three shirts back. Staff refund the price of this shirt, and later perhaps more.

**Why this priority**: every shop needs it, and a mistake costs real money.

**Independent Test**: a paid payment, several refunds, and a provider that fails.

**Acceptance Scenarios**:

1. **Given** a payment of 30.00, **When** staff refund 10.00 and then 20.00, **Then** both are done, and nothing more can be refunded.
2. **Given** a payment of 30.00 with a refund of 20.00, **When** staff refund 10.01, **Then** it is refused, and the answer says how much is left.
3. **Given** two employees who refund the whole payment at the same moment, **When** both send it, **Then** the buyer gets the money once.
4. **Given** a provider that does not answer, **When** the shop asks again, **Then** the buyer gets the money once, and until then the amount counts as refunded.
5. **Given** a provider that refuses a refund, **When** the shop learns it, **Then** the amount can be refunded again.

---

### User Story 2 - Take money that is only held (Priority: P2)

Some companies first hold the money at the bank of the buyer. Staff take it when they send the goods.

**Why this priority**: many shops may take the money only when they ship.

**Independent Test**: a provider that holds money.

**Acceptance Scenarios**:

1. **Given** a payment that is held, **When** staff take all or a part of it, **Then** the shop has this amount, and can refund at most this amount.
2. **Given** a payment that is held, **When** staff refund before it is taken, **Then** it is refused.
3. **Given** a payment that is taken already, **When** staff take it again, **Then** it is refused.

---

### User Story 3 - See the money (Priority: P2)

Staff see for each payment what was taken, what went back, and what is still on its way.

**Why this priority**: without it, nobody knows how much can be refunded.

**Independent Test**: the answer for a payment after each step.

**Acceptance Scenarios**:

1. **Given** a payment with refunds, **When** staff read its money, **Then** they see every step with its state, and what can still be refunded.
2. **Given** a payment at the door or by transfer that staff have received, **When** they give money back by hand and enter it, **Then** it counts like any other refund.

### Edge Cases

- The provider says that it has refunded another amount: this is a mistake that a person must look at. It never counts as done.
- The provider cannot refund: it is refused at once.
- The payment is declined or still open: there is nothing to refund.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Staff MUST be able to refund a part of a payment, several times, with their own permission.
- **FR-002**: All refunds of a payment that are not refused MUST together never be more than what was taken, also at the same moment.
- **FR-003**: Each refund and each capture MUST have its own key for the provider, which is the same in every request for it.
- **FR-004**: The shop MUST ask the provider until it has a result, also after a crash. A missing answer MUST NOT count as refused.
- **FR-005**: A provider MUST be able to say that it only holds the money. Then staff MUST be able to take it once, all or a part.
- **FR-006**: Only money that was taken MUST be refundable.
- **FR-007**: Staff MUST be able to enter a refund that they have made by hand, for payments without a company.
- **FR-008**: Staff MUST see what was taken, refunded and is on its way, and every step.
- **FR-009**: Each result MUST be in the change log exactly once. Other modules MUST be able to start a refund together with their own change.
- **FR-010**: The test providers MUST support refunds, and one of them MUST hold the money first.

### Key Entities

- **Move**: money of one payment that is taken (capture) or given back (refund), with an amount, a state and a key.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: In 1,000 random refunds with lost requests, lost answers and refusals, the bank has given back exactly what the shop says, and never more than was paid.
- **SC-002**: Of 100 refunds of a whole payment at the same moment, exactly one is saved.
- **SC-003**: The shop saves a refund in less than 25 ms in 99 of 100 cases, with a million old payments.

## Assumptions

- A refund belongs to a payment. Which goods came back is not known here: orders come with O5, and credit notes with N1.
- Letting held money go without taking it comes with O5.
- Money is taken by staff. Taking it with a parcel comes with O6.
- After a capture of a part, the rest is not taken any more, because many companies allow only one.
- Notices do not speed up refunds. The shop asks by itself.
