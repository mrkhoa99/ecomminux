# Feature Specification: Agents for staff and shoppers

**Created**: 2026-12-31

**Status**: Building

**Map code**: G1. **Needs**: O10 (sums), D7 (one product for shoppers), W2

**Input**: "Admin talks to agent about the today orders, weekly orders and monthly order. A user will chat with our agent, and place an order with our agent." And: "Our agent will be able to get the live data and generate the reports automatically, not hard code. It's only for the report."

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Staff ask about orders (Priority: P1)

1. **Given** orders of now, **When** staff ask about any days, **Then** the agent asks the shop, and shows a report with the exact amounts of the shop.
2. **Given** a person without `sales.view`, **When** they ask, **Then** they get nothing that the shop would not give them.

### User Story 2 - A shopper orders by talking (Priority: P1)

1. **Given** a shopper who describes a wish, **When** they talk to the agent, **Then** it finds products, fills the cart and prepares the order.
2. **Given** a prepared order, **When** the shopper clicks the button, **Then** the order is placed once, with the total that they have seen.

### User Story 3 - Speak instead of typing (Priority: P2)

1. **Given** a shop with the speech files, **When** somebody presses "Speak" and asks, **Then** their words appear while they speak, and go to the agent after a pause.
2. **Given** a word that was heard wrongly, **When** the agent answers, **Then** the person sees the words and the cart, and still orders with a click.

### Edge Cases

- **No microphone, or no permission**: the page says so, and typing works.

- **The cart changes after the order was prepared**: the old button does not order.
- **The model does not answer, or refuses**: the page says so, and the shop works without it.
- **A preview without a model**: the server uses prepared sentences, and every page says so.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The agent of staff MUST only have tools that read, and MUST use the session of the person who asks.
- **FR-002**: Amounts in reports MUST come from the shop, without passing through the model.
- **FR-003**: No tool may place an order. Only a click of the shopper does.
- **FR-004**: Names, email addresses, streets, keys and sessions MUST NOT reach the model.
- **FR-005**: The key of the model MUST only be on the server.
- **FR-006**: Questions MUST have limits: their length, their number in a conversation, and their number in an hour for all people together.
- **FR-007**: "Today" MUST be the day of the shop.
- **FR-008**: Without a model, the pages MUST say that the answers are prepared.

- **FR-009**: Speech MUST become text on the computer of the person. The sound MUST NOT be sent anywhere.

## Success Criteria *(mandatory)*

- **SC-001**: A shopper gets from a wish to a confirmed order with three messages and one form.

## Assumptions

- Conversations are only in the memory of one server, for two hours.
- A country and a postcode reach the model, because delivery depends on them. So does everything that somebody writes into the chat.
