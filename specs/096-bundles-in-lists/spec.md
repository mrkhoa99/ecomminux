# Feature Specification: Bundles in lists

**Feature Branch**: `096-bundles-in-lists`

**Created**: 2026-12-30

**Status**: Draft. To be built later

**Map code**: C21. **Needs**: C9, C20, P4 (prices in the index), X3 (search and filters)

**Input**: "I think we can build the bundle product later. For now, please create specs for it, following the Magento bundle product." This spec shows bundles in categories and in the search, in the module `search`.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A list shows a price (Priority: P1)

A bundle has no single price before the buyer chooses.

**Independent Test**: put a bundle in a category, and read the list.

**Acceptance Scenarios**:

1. **Given** a bundle that costs 520 to 900, **When** it is in a list, **Then** the list has both prices, and says whether staff want "from 520" or "520 to 900".
2. **Given** a filter from 500 to 600, **When** a visitor uses it, **Then** the bundle is found, because it can be bought for that.

### User Story 2 - The list follows the parts (Priority: P1)

Prices and stock belong to the parts, so the bundle changes with them.

**Independent Test**: change the price and the stock of a part, and read the list.

**Acceptance Scenarios**:

1. **Given** the cheapest camera becomes cheaper, **When** the index has followed, **Then** the bundle has another lowest price.
2. **Given** the last camera of a required option is sold, **When** the index has followed, **Then** the bundle is shown as not available.

### User Story 3 - A part leads to its bundles (Priority: P3)

On the page of a camera, the shop suggests the sets that contain it.

**Independent Test**: ask for the bundles of a variant.

**Acceptance Scenarios**:

1. **Given** a camera in two sets, one of them a draft, **When** a visitor asks, **Then** only the active set is in the answer.

### Edge Cases

- **No option is required**: the lowest price is the cheapest single part, because something must be chosen.
- **A part in 5,000 bundles changes**: the index takes the bundles in portions, and the shop stays fast.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: A bundle in a list MUST have its lowest and its highest price for one bundle, with the usual number of pieces, among the parts that can be bought.
- **FR-002**: The lowest price MUST use the cheapest part of each required option. The highest MUST use the dearest of each option with one choice, and all parts of the others.
- **FR-003**: Staff MUST be able to choose for each bundle whether a page shows the range or only the lowest price.
- **FR-004**: Sorting and filtering by price MUST treat a bundle by the rules of P4 with its lowest price.
- **FR-005**: A change of the price, stock, state or offer of a part MUST reach the bundle without a rebuild, also at the start and end of a reduction.
- **FR-006**: A bundle that cannot be bought MUST be treated in lists like a product that is sold out.
- **FR-007**: A visitor MUST be able to ask for the active bundles of a part that the channel offers.
- **FR-008**: The names and article numbers of the parts MUST NOT make a bundle appear in the search, unless staff turn this on.

### Key Entities

- **Price range**: the lowest and highest price of a bundle in a market.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: For 1,000 random bundles, the range is the same as from trying all choices.
- **SC-002**: The speed of lists in P4 and X3 stays the same with 10,000 bundles among 100,000 products.

## Assumptions

- The range is for one bundle and for buyers without a group, like all prices in lists.
- The need to follow the parts is the largest work here, so it is a spec of its own.
