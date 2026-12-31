# Feature Specification: Stock in the admin

**Created**: 2026-12-31

**Status**: Building

**Map code**: W8. **Needs**: W3 (products in the admin), W7 (send and cancel orders), I1 (stock levels), I2 (reservations)

**Input**: "Write the W8 spec and start building it": staff see how many pieces of each product are at each location, and how many are held for orders. They correct a number with a reason, and look up who changed it and when. The API can do all of this. Only the pages are missing.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - See the stock (Priority: P1)

**Independent Test**: a product with two variants. One is counted and partly ordered, the other was never counted.

**Acceptance Scenarios**:

1. **Given** a product, **When** staff open it, **Then** they see for each variant what is on the shelf, what orders hold, and what is left to sell.
2. **Given** a location, **When** staff open "Stock", **Then** they see all variants that were counted there.
3. **Given** a variant that nobody has counted, **When** staff look at it, **Then** the page says so, and does not show zero.
4. **Given** pieces that are held, **When** staff open the variant, **Then** they see which orders hold them.

### User Story 2 - Correct the stock (Priority: P1)

**Independent Test**: two pieces are broken, and then more are taken away than there are.

**Acceptance Scenarios**:

1. **Given** a variant, **When** staff correct it, **Then** they choose what has happened, and enter only how many pieces. The page knows if they are added or taken away.
2. **Given** three pieces, **When** staff take away five, **Then** the problem is at the field, nothing has changed, and what was written stays.

### User Story 3 - Count a shelf (Priority: P1)

**Independent Test**: a product with three variants, of which staff count two. Somebody else changes one of them meanwhile.

**Acceptance Scenarios**:

1. **Given** a product, **When** staff count it at a location, **Then** all counted variants are saved together, and those left empty stay as they are.
2. **Given** a level that has changed since the page was opened, **When** staff save, **Then** nothing is saved, and the page says that they must look at the shelf again.

### User Story 4 - Look up what happened (Priority: P2)

**Independent Test**: a count, a correction and a parcel, by two people.

**Acceptance Scenarios**:

1. **Given** a variant, **When** staff open it, **Then** they see each change with its time, its reason, its note and the level after it, the newest first.
2. **Given** the permission for the audit record, **When** staff open the variant, **Then** they also see who has done it.

### Edge Cases

- **The answer is lost** after a correction: sending the same again does not change the stock twice.
- **Fewer pieces than are held:** nothing is left to sell, and never a number below zero.
- **No location yet:** the page says that one is needed first.
- **One location only:** nobody has to choose it.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: All pages and parts MUST belong to the module `inventory`. The page of a product gets them through its place.
- **FR-002**: Each page, part and button MUST need the permission of its request: `inventory.view`, `inventory.edit`, `audit.view`.
- **FR-003**: "Never counted" and zero MUST look different everywhere.
- **FR-004**: A count MUST send the versions that were read with the numbers on the page.
- **FR-005**: After each change, the page MUST show the stock as it is now, without loading it again by hand.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: From the page of a variant, a broken piece is taken away with one choice and one number.
- **SC-002**: `npm run look` measures no problem on the new pages.

## Assumptions

- Adding locations, and choosing those of a market, get their own spec. Until then, the [guide](../../docs/guides/count-stock.md) shows them with the API.
- The history of the stock has no names. They come from the audit record, which is a list of its own with its own permission, and is kept for a year.
- The API gives the ID of an order that holds pieces, and not its number. The page links to the order.
- The list of a location is in the order of the variants. To find one product, staff use the search of the products.
