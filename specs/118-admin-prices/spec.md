# Feature Specification: Prices in the admin

**Created**: 2026-12-31

**Status**: Building

**Map code**: W10. **Needs**: W3 (products in the admin), P1 (base prices), T1 (tax)

**Input**: "Write the W10 spec and start building it, without price lists for now": staff see and set the price of each variant in each market, and see which variants have none. The API can do all of this. Only the pages are missing.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Set prices (Priority: P1)

**Independent Test**: a new product with three variants, of which one gets another price than the others.

**Acceptance Scenarios**:

1. **Given** a product, **When** staff open it, **Then** they see the price of each variant in each market, and where there is none.
2. **Given** many variants, **When** staff enter one price for all, **Then** it is in every field, and they can still change single ones before they save.
3. **Given** a text that is no price, such as `12,50`, **When** staff save, **Then** the problem is at this line with an example, nothing is saved, and what was written stays.
4. **Given** a price that somebody else has changed meanwhile, **When** staff save, **Then** nothing is saved, and the page offers to load the prices again.

### User Story 2 - Remove a price (Priority: P2)

**Independent Test**: empty one of two prices.

**Acceptance Scenarios**:

1. **Given** a price, **When** staff empty its field, **Then** the page says before they save that nobody can buy this variant in the market any more.

### User Story 3 - Find missing prices (Priority: P1)

**Independent Test**: a product that is for sale, with and without a price.

**Acceptance Scenarios**:

1. **Given** a market, **When** staff open "Missing prices", **Then** they see the variants that could be sold there if they had a price, and get from each to its prices in this market.
2. **Given** a variant from this list, **When** it gets a price, **Then** it is no longer there.

### Edge Cases

- **No price is not zero.** Zero means free.
- **The answer is lost** after saving: sending the same again saves it once.
- **One market only:** nobody has to choose it.
- **Prices with or without tax:** the page says which of them this market has, to people who may see it.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: All pages and parts MUST belong to the module `pricing`. The page of a product gets them through its place.
- **FR-002**: Each page, part and button MUST need the permission of its request: `pricing.view`, `pricing.edit`.
- **FR-003**: "No price" and zero MUST look different everywhere.
- **FR-004**: A change MUST send the versions that were read with the prices on the page, and only the prices that are different.
- **FR-005**: The admin MUST send a price as it was written, and never as a number of JavaScript, which would lose digits.
- **FR-006**: All prices of one market MUST be saved together, or none.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A product with many variants of the same price gets it with one number and two clicks.
- **SC-002**: `npm run look` measures no problem on the new pages.

## Assumptions

- Price lists, such as sales and prices of a group, get their own spec. The page says that a list can make a price lower.
- The names and currencies of markets need `catalog.view`. Staff who set prices have it, because they come from the product.
- Nothing is converted between currencies, as in the API.
