# Feature Specification: Staff find products by name

**Feature Branch**: `108-find-products-by-name`

**Created**: 2026-12-30

**Status**: Built. Written without separate approval

**Map code**: C22. **Needs**: C1 (products), C10 (product types)

**Input**: The list of products in the admin (W3) needs a field to look for a name. Until now, staff could only ask for an SKU, a state or a type.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Find by words (Priority: P1)

**Independent Test**: products with accents, signs and equal words.

**Acceptance Scenarios**:

1. **Given** "Blue T-Shirt" and "Red t-shirt", **When** staff look for `shi`, **Then** they get both, and for `shirt red` only the second.
2. **Given** "Crème Brûlée", **When** staff look for `creme`, **Then** they get it.
3. **Given** a draft, **When** staff look for its name, **Then** they get it. Shoppers do not.
4. **Given** a product with a new name, **When** staff look right after that, **Then** only the new name counts.

### Edge Cases

- **Only signs, such as `!`**: nothing is found.
- **Signs with a meaning for the database**: they are only signs.
- **An archived product**: only with `state=archived`, as in the list.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Each word that staff send MUST be the beginning of a word in the name. Their order, capital letters and accents MUST NOT matter.
- **FR-002**: It MUST work together with the state and the product type, and with pages.
- **FR-003**: Products that shoppers cannot see MUST be found too.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: With 100,000 products, each page comes in less than 100 ms.

## Assumptions

- Only the name of the product itself counts, not the names for a market or a language.
- The products come in the order in which they were added, not by how well they fit.
- At most 10 words count, as in the search for shoppers.
