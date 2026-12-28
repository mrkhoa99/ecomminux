# Feature Specification: Provider notices

**Feature Branch**: `050-provider-notices`

**Created**: 2026-12-28

**Status**: Written without separate approval. The maintainer asked for this

**Map code**: Y2. **Needs**: O2 (finish an order), F9 (HTTP API rules)

**Input**: User description: "Late, repeated and out-of-order notices are safe."

## User Scenarios & Testing *(mandatory)*

A buyer confirms a payment at the bank, and closes the page. The company that takes the money knows the result at once, and sends the shop a **notice**. Until now, the
shop only learned it when it asked again, up to an hour later. But notices are not reliable: they come late, twice, in the wrong order, or from somebody else.

### User Story 1 - The result is there at once (Priority: P1)

A buyer confirms the payment and closes the page. The order is confirmed some seconds later.

**Why this priority**: it is the reason for notices.

**Independent Test**: an order that waits for the buyer, then a notice, with a worker.

**Acceptance Scenarios**:

1. **Given** a payment that waits, **When** its company has a result and sends a notice, **Then** the order gets this result, without the buyer and without a pause.
2. **Given** a company that is slow or fails after its notice, **When** it works again, **Then** the shop still gets the result.

---

### User Story 2 - No notice can do harm (Priority: P1)

Whatever arrives, the payment has the result that the company gives when the shop asks.

**Why this priority**: otherwise anybody could make an order look paid.

**Independent Test**: random notices: late, repeated, in the wrong order, forged and lost.

**Acceptance Scenarios**:

1. **Given** a notice that says "paid" while the company says "waiting", **When** it arrives, **Then** the payment still waits.
2. **Given** a notice that comes again, late, or before an older one, **When** it arrives, **Then** nothing changes that was right.
3. **Given** a notice that is not from the company, **When** it arrives, **Then** it is refused, and the company is not asked.
4. **Given** a notice at the moment when the shop is asking already, **When** the answer is older than the notice, **Then** the shop asks once more.
5. **Given** a notice about something that the shop does not know, **When** it arrives, **Then** it is accepted, and the answer does not say whether it is known.

---

### User Story 3 - Add notices to a provider (Priority: P2)

A developer teaches a provider to read the notices of its company, and tries them without a company.

**Why this priority**: each company has its own form and its own signature.

**Independent Test**: a provider with a signature, and the test provider.

**Acceptance Scenarios**:

1. **Given** a provider that checks a signature, **When** a notice arrives, **Then** it gets the exact bytes and all headers.
2. **Given** a provider without this, **When** a notice arrives, **Then** the address does not exist.

### Edge Cases

- A notice arrives before the shop has saved the answer of the company: it only knows the key then. Both the key and the reference work.
- A payment that has its result already: the notice changes nothing.
- Many notices for one payment at once: the company is not asked for each of them.
- A company sends its own `Authorization` header: the shop does not take it for one of its own keys.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The shop MUST have an address for the notices of each provider that supports them.
- **FR-002**: The shop MUST ask the company for the state of a payment after a notice, and MUST NOT take it from the notice.
- **FR-003**: The provider MUST be able to check that a notice is genuine, with the exact bytes and headers. The shop MUST refuse any other, and do nothing.
- **FR-004**: The shop MUST save the work before it says that it has the notice, and MUST NOT ask the company before that.
- **FR-005**: After the last notice for an open payment, the company MUST be asked at least once, also after a crash or a failure of the company.
- **FR-006**: Many notices for one payment MUST NOT lead to more than one question at a time, and not to one for each notice.
- **FR-007**: The answer to a notice MUST NOT say whether the shop knows the payment.
- **FR-008**: The test provider MUST take notices, so that everybody can try them.

### Key Entities

- **Notice**: a message of a company. It names payments, and is not saved.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: In 1,000 random payments with notices that are lost, late, repeated, in the wrong order and forged, every result is the one of the company, and it comes once.
- **SC-002**: With 200 notices for one payment at the same moment, the company is asked at most 5 times.
- **SC-003**: The shop answers a notice in less than 25 ms in 99 of 100 cases, with a million old payments.

## Assumptions

- Notices about refunds and disputes come with Y3 or later. They are accepted and change nothing.
- A limit for callers that send too much is F20.
- The shop still asks by itself, as before. A shop without notices works too, only slower.
