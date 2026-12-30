# Feature Specification: Bundles

**Feature Branch**: `094-bundles`

**Created**: 2026-12-30

**Status**: Draft. To be built later

**Map code**: C9. **Needs**: C1 (products and variants), C4 (markets and channels), F11 (hooks)

**Input**: "I think we can build the bundle product later. For now, please create specs for it, following the Magento bundle product." This is the first of eight specs. It says what a bundle is and which choices are allowed, in a new module `bundle`.

## What Magento does, and where it is

| Magento | Spec |
|---|---|
| Options (required, four ways to show them) and parts (usual choice, number, "user defined") | C9, this one |
| Dynamic or fixed price, price or percentage of a part, special and tier prices as percentages | [C20](../095-bundle-prices/spec.md) |
| "Price range" or "As low as", stock status, bundles suggested at their parts | [C21](../096-bundles-in-lists/spec.md) |
| A line in the cart with its parts | [A4](../097-bundles-in-cart/spec.md) |
| Discounts, tax and weight, from the bundle or from its parts | [A5](../098-bundle-totals/spec.md) |
| The order keeps the choice, and the stock of the parts is taken | [O8](../099-order-bundles/spec.md) |
| Ship together or separately | [O9](../100-send-bundles/spec.md) |
| The bundle and its parts on invoices and credit notes | [N2](../101-bundles-on-invoices/spec.md) |

They are built in this order. A bundle cannot be sold before O8, so C9 refuses to offer one until then.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Staff put a bundle together (Priority: P1)

A shop sells a camera set. The buyer must take one of three cameras, and can add bags and a memory card.

**Independent Test**: create a product as a bundle with options, read it again, and change it.

**Acceptance Scenarios**:

1. **Given** an active product with one variant, **When** staff give it the options "Camera" (required, one of three) and "Extras" (any of four), **Then** the product is a bundle, and everybody can read its options in their order.
2. **Given** a part that is a bundle itself or a download, **When** staff add it, **Then** it is refused, and the answer names the part.
3. **Given** two people who change the same bundle, **When** both save, **Then** the second one is refused, and nothing is lost.

### User Story 2 - Only allowed choices are accepted (Priority: P1)

A buyer sends a choice, and other modules ask whether it is allowed.

**Independent Test**: send correct and wrong choices to the check.

**Acceptance Scenarios**:

1. **Given** a required option without a choice, **When** the choice is checked, **Then** it is refused, and the answer names the option.
2. **Given** an option for one choice, **When** two are sent, **Then** it is refused.
3. **Given** a part whose number is fixed at 2, **When** the buyer asks for 3, **Then** it is refused. If staff let the buyer decide, it is allowed.

### User Story 3 - A page can show what is possible (Priority: P2)

The storefront shows the options with their usual choice, and what cannot be bought now.

**Independent Test**: sell all of one part, and read the bundle as a visitor.

**Acceptance Scenarios**:

1. **Given** a camera that is sold out, **When** a visitor reads the bundle, **Then** the camera is marked as not available, and the others can be chosen.
2. **Given** a required option without any part that can be bought, **When** a visitor reads the bundle, **Then** the whole bundle cannot be bought.

### Edge Cases

- **The same part in two options**: is allowed. Its pieces are added up when stock is checked.
- **A part is archived or not offered in a channel**: it cannot be chosen there. The bundle stays.
- **A product with several variants**: cannot become a bundle. The options of the bundle are its variety.
- **Options change while a bundle is in a cart**: the cart checks the choice again (A4). Orders keep their own copy (O8).

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Staff MUST be able to make a product with exactly one variant a bundle, with 1 to 50 options of 1 to 100 parts each, saved together or not at all.
- **FR-002**: An option MUST have a name, a place in the order, whether it is required, and how it is shown: a list, buttons, checkboxes or a list with several choices. The first two allow one choice, the others several. Names MUST be possible in each language.
- **FR-003**: A part MUST be a variant that is not a bundle and not a download. It has a place in the order, a number of pieces, and may be the usual choice.
- **FR-004**: Staff MUST be able to let the buyer decide the number of pieces of a part, only in an option with one choice.
- **FR-005**: Staff MUST be able to choose for each bundle whether its price, its article number and its weight are its own or come from the parts, and whether it is sent together or in parts. Whether the price is its own MUST NOT change after the bundle was saved.
- **FR-006**: Other modules MUST be able to check a choice. The answer MUST name each problem with its option, and MUST give the parts with their pieces in a fixed order.
- **FR-007**: A bundle can be bought only if each required option has a part that can be bought in the channel with enough stock. At least one part MUST be chosen, also if no option is required.
- **FR-008**: The bundle itself MUST have no stock. The number that is available for a choice MUST be what its parts allow, with the same part added up.
- **FR-009**: Everybody MUST be able to read the options of a bundle that is offered in a channel, without learning about parts that are not offered there.
- **FR-010**: Reading and changing for staff MUST have their own permissions. Every change MUST be in the change log.

### Key Entities

- **Bundle**: a product whose variant is made of parts.
- **Option**: one question to the buyer, such as "Which camera?".
- **Part**: a variant that answers an option, with its pieces.
- **Choice**: the parts and pieces that a buyer takes.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: Not one of 10,000 random choices is judged differently from a slow and simple check.
- **SC-002**: A bundle with 10 options of 20 parts is read in less than 50 ms in 99 of 100 cases.
- **SC-003**: While 10 people change the same bundle, no accepted change is lost.

## Assumptions

- In Magento, a bundle can hold only simple and virtual products. In this platform, these are variants, so a part can also be one size of a shirt.
- The limits for options and parts are ours, so that one request stays fast.
- The kind of price is fixed after saving, because carts, price rules and reports depend on it.
- **Written from what Magento does, in our own words.** No code or table of Magento is used (constitution, principle VIII).
