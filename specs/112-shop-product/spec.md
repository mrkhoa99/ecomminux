# Feature Specification: One product for shoppers

**Feature Branch**: `114-admin-orders`

**Created**: 2026-12-31

**Status**: Building

**Map code**: D7. **Needs**: the product index with prices (P4)

**Input**: "I want to build a storefront. A user will chat with our agent, and place an order with our agent." Shoppers can find products, but nothing public says which variants a product has.
Without the ID of a variant, nobody can fill a cart.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Open a product (Priority: P1)

**Independent Test**: a product with two sizes and a private attribute, read without a key.

**Acceptance Scenarios**:

1. **Given** a product of an open channel, **When** a shopper opens it, **Then** they get its name in their language, its image, its attributes, and each variant with its options and its price for one piece.
2. **Given** a private attribute, **When** a shopper opens the product, **Then** nothing of it is in the answer.
3. **Given** a product that the channel does not sell, a draft or a closed channel, **When** somebody asks for it, **Then** the answer is the same as for an ID that does not exist.

### Edge Cases

- **A variant without a price** is there with the price `null`, and cannot be bought.
- **An attribute that has just become private** is gone at once, also before the index is written again.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Everybody MUST be able to read one product of an open channel, with the variants that the index has.
- **FR-002**: The answer MUST have only public attributes, of the product and of its variants.
- **FR-003**: Prices MUST be those of this moment in the market of the channel, as in the list.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: With only the public API, a shopper gets from a search to a cart with the right variant.

## Assumptions

- Stock is not there. The cart says what is available.
- The answer is not kept in the cache yet. It reads a few rows by their ID.
