# Feature Specification: Totals with bundles

**Feature Branch**: `098-bundle-totals`

**Created**: 2026-12-30

**Status**: Draft. To be built later

**Map code**: A5. **Needs**: A4, A3 (cart totals), M1 (promotions), S1 (shipping rates), T1 (tax calculation), O4 (calculation record)

**Input**: "I think we can build the bundle product later. For now, please create specs for it, following the Magento bundle product." This spec decides what counts for discounts, tax and shipping, in the module `checkout`.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Tax follows the kind of price (Priority: P1)

A set can have parts with different rates, such as a book and a toy.

**Independent Test**: calculate the same set with both kinds of price.

**Acceptance Scenarios**:

1. **Given** a price from the parts, a book with 5 percent and a toy with 20 percent, **When** the total is read, **Then** each part has its own rate.
2. **Given** the bundle's own price, **When** the total is read, **Then** the whole bundle has the rate of the bundle.

### User Story 2 - Discounts are shared exactly (Priority: P1)

A promotion takes 10 percent off all sets.

**Independent Test**: use percentages, amounts and free pieces.

**Acceptance Scenarios**:

1. **Given** 10 percent off a bundle whose price comes from the parts, **When** the total is read, **Then** each part has its share, and the shares add up.
2. **Given** a promotion for the category of the camera only, **When** the price comes from the parts, **Then** only the camera is cheaper.
3. **Given** the same promotion, **When** the bundle has its own price, **Then** it does not count, because the bundle is not in that category.

### User Story 3 - Shipping knows the weight (Priority: P2)

The price of a parcel depends on the weight.

**Independent Test**: use the bundle's own weight and that of the parts.

**Acceptance Scenarios**:

1. **Given** a weight from the parts, 300 g and two times 100 g, **When** shipping is asked, **Then** it uses 500 g.
2. **Given** only parts that are not shipped, **When** shipping is asked, **Then** the bundle is not shipped.

### Edge Cases

- **A part without a weight**: shipping is not known, as for any other variant without one.
- **A free bundle**: a bundle counts as one piece for free pieces, never its parts.
- **A set of a shipped and a virtual part**: the bundle is shipped, and only the shipped part has a weight.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: If the price comes from the parts, tax MUST be calculated for each part with its own class. Otherwise, it MUST be calculated for the bundle with the class of the bundle.
- **FR-002**: A promotion for products or categories MUST look at the bundle and, only if the price comes from the parts, also at the parts. If the bundle itself fits, all its parts MUST fit.
- **FR-003**: The discount of a bundle whose price comes from the parts MUST be shared among them in proportion to their value, and MUST add up exactly. It MUST NOT count twice.
- **FR-004**: For free pieces and for numbers of pieces, a bundle MUST count as one piece.
- **FR-005**: The weight MUST be the bundle's own, or the sum of its shipped parts. A missing weight MUST NOT count as zero.
- **FR-006**: A bundle MUST be shipped if one of its chosen parts is.
- **FR-007**: The answer MUST have the value, discount and tax of each line, and of each part if the price comes from the parts. They MUST add up exactly.
- **FR-008**: The facts for calculating an order again MUST contain the choice and the prices of the parts. Orders with older facts MUST still give the same result.
- **FR-009**: Modules that replace the calculation of tax or shipping MUST get lines that they already understand.

### Key Entities

- **Taxed piece**: a line without parts, a bundle with its own price, or a part of another bundle.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: Not one of 10,000 random carts with bundles differs from a slow and simple calculation, and all add up exactly.
- **SC-002**: All orders from before this spec are calculated again with the same result.

## Assumptions

- This is not tax advice. Some countries have rules for sets with different rates, so a shop that gives such a set its own price and one rate should ask a tax adviser.
- Promotions, shipping and tax get lines with values from the checkout, so their own rules do not change.
