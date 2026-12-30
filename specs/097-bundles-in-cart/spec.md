# Feature Specification: Bundles in the cart

**Feature Branch**: `097-bundles-in-cart`

**Created**: 2026-12-30

**Status**: Draft. To be built later

**Map code**: A4. **Needs**: C9, C20, A1 (cart lines), A2 (guest cart after sign-in)

**Input**: "I think we can build the bundle product later. For now, please create specs for it, following the Magento bundle product." This spec puts a bundle with its choice into the cart, in the module `cart`.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A buyer adds a bundle (Priority: P1)

The buyer chooses the parts and adds the bundle.

**Independent Test**: add a bundle and read the cart.

**Acceptance Scenarios**:

1. **Given** a correct choice, **When** a guest adds it, **Then** the cart has one line with the bundle, and the parts below it.
2. **Given** the same bundle with the same choice, **When** it is added again, **Then** the line has two pieces.
3. **Given** the same bundle with another camera, **When** it is added, **Then** there are two lines.

### User Story 2 - A buyer changes the choice (Priority: P2)

The buyer takes another camera without starting again.

**Independent Test**: change the choice of a line.

**Acceptance Scenarios**:

1. **Given** a line with camera A, **When** the buyer chooses camera B, **Then** the line keeps its place and has the new price.
2. **Given** another line that has this choice already, **When** the buyer changes to it, **Then** both lines become one.

### User Story 3 - The cart says what is wrong (Priority: P1)

Something can change after the bundle was added.

**Independent Test**: sell a part, and take a part out of the bundle.

**Acceptance Scenarios**:

1. **Given** 6 mugs, 2 in each set, **When** the buyer wants 4 sets, **Then** the line says that 3 are available.
2. **Given** a set with the last mug and a line with a single mug, **When** the cart is read, **Then** the second line says that there are not enough, because both need the same mug.
3. **Given** a part that is not in the bundle any more, **When** the cart is read, **Then** the line says that the choice must be made again.

### Edge Cases

- **A buyer adds a bundle without a choice**: the usual choices count if they are allowed. Otherwise it is refused.
- **Guest and customer have the same bundle**: only lines with the same choice join, by the rules of A2.
- **Many parts**: a cart has at most 100 lines, and at most 1,000 parts in all of them, because one order can reserve 1,000 variants.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Everybody MUST be able to add a bundle with a choice to their own cart. A wrong choice MUST be refused with the problems of C9.
- **FR-002**: The same bundle with the same choice MUST be one line. Another choice MUST be another line.
- **FR-003**: Each line MUST have a name of its own, so that two lines with the same bundle can be changed and removed. Lines without a choice MUST go on working as now.
- **FR-004**: A buyer MUST be able to replace the choice of a line in one step. A line that is then the same as another MUST join it.
- **FR-005**: Reading MUST give the parts of a bundle with option, article number, pieces and price, and the total by C20.
- **FR-006**: Reading MUST say why a bundle cannot be bought: a choice that is not allowed any more, no price, or not enough pieces.
- **FR-007**: The pieces of a variant MUST be added up over all lines, inside and outside of bundles, before it is compared with the stock.
- **FR-008**: A module that refuses a line MUST see the parts too.
- **FR-009**: The article number of a bundle that uses those of its parts MUST be its own, followed by those of the parts in their order.
- **FR-010**: Changes at the same moment MUST all count. Every change MUST be in the change log.

### Key Entities

- **Line**: a variant with its pieces, and for a bundle the choice.
- **Choice of a line**: the parts, and the pieces in one bundle.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: After random changes of one cart from 10 callers at once, no accepted change is lost, and no two lines are the same.
- **SC-002**: A cart with 100 bundles of 10 parts is read in less than 100 ms in 99 of 100 cases.

## Assumptions

- A1 allows each variant once in a cart. This spec changes that rule, and old clients that name a line by its variant keep working for variants that are not bundles.
- A bundle stays one line for the buyer, also if its price comes from the parts.
