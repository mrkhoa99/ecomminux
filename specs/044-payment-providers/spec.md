# Feature Specification: Payment providers

**Feature Branch**: `044-payment-providers`

**Created**: 2026-12-28

**Status**: Written without separate approval. The maintainer asked for this

**Map code**: Y1. **Needs**: F2 (money), F5 (safe retries), F12 (replaceable services)

**Input**: User description: "A test provider can approve, decline and time out."

## User Scenarios & Testing *(mandatory)*

A payment provider is a company that takes the money, such as Stripe or PayPal. The worst mistakes happen when it does not answer: the
buyer pays twice, or pays and gets nothing. So the rules for this case come first, before any real provider and before orders.

Orders do not exist yet (O1). Until then, staff can try a payment with the test provider.

### User Story 1 - Approve and decline (Priority: P1)

A staff member tries a payment with the test provider, and sees whether it was approved or declined.

**Why this priority**: it is what the spec is for.

**Independent Test**: payments with each test token.

**Acceptance Scenarios**:

1. **Given** the token `approve`, **When** the payment is made, **Then** it is approved, with the reference of the provider.
2. **Given** a token that is declined, **When** the payment is made, **Then** it is declined, with a reason that a buyer may see.
3. **Given** an approved or declined payment, **When** any other answer comes later, **Then** nothing changes.
4. **Given** something that is paid or being paid, **When** a second payment for it begins, **Then** it is refused. After a declined one, it is possible.

---

### User Story 2 - No answer (Priority: P1)

The provider takes the money, but its answer never arrives. The shop does not guess. It asks again until it knows.

**Why this priority**: guessing costs the buyer or the shop money.

**Independent Test**: a provider that stops at each point, and a shop that is stopped at each point.

**Acceptance Scenarios**:

1. **Given** a provider that approves and does not answer, **When** the time is over, **Then** the payment is open, neither approved nor declined.
2. **Given** an open payment, **When** the shop asks again, **Then** it gets the real result, and the buyer has paid once.
3. **Given** a request that never reached the provider, **When** the shop asks again, **Then** the payment is made now, once.
4. **Given** a program that stops at any point, **When** nobody does anything, **Then** a worker finishes the payment.
5. **Given** a payment that the buyer must confirm at the bank, **When** the provider says so, **Then** the payment waits, with the address for the buyer.

---

### User Story 3 - Choose what a market offers (Priority: P2)

Staff choose the payment methods of each market, their names and their order. Buyers see them.

**Why this priority**: a checkout needs it, but the rules above do not.

**Independent Test**: two markets with different methods.

**Acceptance Scenarios**:

1. **Given** a new shop, **When** a buyer asks, **Then** there are no methods. The test provider is never on by itself.
2. **Given** methods for Europe, **When** a buyer in a channel of Europe asks, **Then** they come in the order of the staff. Another market does not have them.
3. **Given** a module that adds a provider, **When** staff read the providers, **Then** it is there. A shop can have several.

### Edge Cases

- The provider approves another amount: the payment stays open, and the log says why. It never counts as paid.
- The provider gives a reference that another payment has, or another one than before: the same.
- Two parts of the program ask about one payment at the same moment: only one of them asks the provider.
- A client sends a card number instead of a token: refused. Card numbers must never reach the shop.
- An order that costs nothing: it needs no payment, so an amount of zero is refused.
- Staff remove a method while a payment is open: the payment is still finished.
- A provider's module is removed while a payment is open: it stays open, and the log says why.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Modules MUST be able to add payment providers. A shop can have several, each with its own code.
- **FR-002**: A payment MUST be saved before the provider hears of it, together with the change that needs it. Each payment MUST have its own key, which is the same in every request to the provider.
- **FR-003**: The provider MUST NOT be asked while a transaction is open, and MUST NOT take longer than 20 seconds.
- **FR-004**: An error, a missing answer or a wrong answer MUST leave the payment open. It MUST NOT count as approved or as declined.
- **FR-005**: The first final result MUST stay. Each new state MUST be in the change log, once.
- **FR-006**: An open payment MUST be finished without help, also after a crash at any point. Only one request at a time MUST go to the provider for each payment.
- **FR-007**: Something MUST NOT have two payments that are open or approved.
- **FR-008**: A payment MUST have an amount above zero in the currency of its market. A text that looks like a card number MUST be refused. A token MUST be deleted after the final result, and MUST NOT be in an answer or a log.
- **FR-009**: Staff MUST be able to set the methods of a market. Buyers MUST see only these. Reading and changing MUST have their own permissions.
- **FR-010**: A test provider MUST approve, decline, not answer, and wait for the buyer. Staff MUST be able to try a payment, but only with a test provider. Everybody MUST see that a method or payment is a test.

### Key Entities

- **Provider**: takes the money. A module adds it.
- **Payment method**: a provider that a market offers, with a name for buyers.
- **Payment**: an amount, what it is for, and its state: new, sent, waiting for the buyer, approved or declined.
- **Token**: a text from the provider that stands for the card. Only the provider can use it.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: In at least 1,000 random payments with lost requests, lost answers and crashes, no buyer pays twice, and every result is the one of the provider.
- **SC-002**: While 20 callers finish the same payment, the provider gets one request.
- **SC-003**: The shop adds less than 25 ms to the time of the provider in 99 of 100 cases.

## Assumptions

- "Approved" means that the provider holds the money for the shop. Taking and giving it back is Y3.
- The provider makes sure that the same key never pays twice. Nearly all providers can do this. For another one, its module must do it.
- The buyer enters the card on a page or in a form of the provider, which gives the token.
- A payment that a buyer never confirms is declined by the provider after a while.
- Messages that a provider sends by itself come with Y2. Until then, the shop asks.
- What happens with an order after a result is O2. It learns about it from the change log.
- The first real provider is a module of its own, and is not part of this spec.
