# Feature Specification: A small storefront

**Created**: 2026-12-31

**Status**: Building

**Map code**: G2. **Needs**: G1, D7

**Input**: "I want to build a storefront. A user will chat with our agent, and place an order with our agent." This is the smallest one that shows this.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Look around and talk (Priority: P1)

1. **Given** an open channel, **When** a shopper opens the website, **Then** they see its products with prices, and the agent beside them.
2. **Given** a product with variants, **When** a shopper chooses one, **Then** it is in the cart, and the agent knows the same cart.
3. **Given** a prepared order, **When** the shopper fills in the form and clicks, **Then** they see the number of the order.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The website MUST use only the public API and the server of the agents, under one address.
- **FR-002**: Prices MUST be those of now, and never those of the build.
- **FR-003**: It MUST work on a phone and with the keyboard.

## Success Criteria *(mandatory)*

- **SC-001**: axe finds no problem on the home page, a product, and the chat with an order.

## Assumptions

- No page for the cart and the checkout yet, no sign-in, and only English. These get their own specs.
