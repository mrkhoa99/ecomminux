# Feature Specification: Products in the admin

**Feature Branch**: `106-admin-products`

**Created**: 2026-12-30

**Status**: Built

**Map code**: W3. **Needs**: W1, W2, C1 (products), C2 (attributes), C6 (images), C22 (find by name)

**Input**: "Keep the admin in the same repository", as four specs: the basic admin with sign-in, places for modules, products, and skills with agents. "Also, we should add Skills and Agents for building a new admin UI." Staff can find, add and edit products. The pages belong to the module `catalog` and use only what W2 gives to every module.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Staff find a product (Priority: P1)

A list with all products, in pages.

**Independent Test**: use a shop with 100,000 products.

**Acceptance Scenarios**:

1. **Given** many products, **When** staff filter by state and enter an SKU, **Then** they see the product, and the address in the browser has the filters.
2. **Given** a product that they open, **When** they go back, **Then** they are at the same place in the list.

### User Story 2 - Staff add and edit a product (Priority: P1)

Name, description, options, variants, attributes and images.

**Independent Test**: add a shirt with six variants, and edit it with two people.

**Acceptance Scenarios**:

1. **Given** a new shirt with three sizes and two colours, **When** staff save it, **Then** it has six variants, and is a draft.
2. **Given** an SKU that is taken, **When** staff save, **Then** the message is at that variant, and nothing else is lost.
3. **Given** somebody else has saved meanwhile, **When** staff save, **Then** they see that it has changed, and do not write over it.

### User Story 3 - A module adds to these pages (Priority: P2)

Another module needs a column and a panel here.

**Independent Test**: add both from an example module.

**Acceptance Scenarios**:

1. **Given** the example module, **When** staff open the list and a product, **Then** the column and the panel are there, without a change in `catalog`.

### Edge Cases

- **A product with 1,000 variants**: the page stays fast, because only the visible lines are drawn.
- **Only the permission to look**: the fields cannot be changed, and there is no button to save.
- **Leaving a page with changes**: the admin asks first.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Staff MUST see all products in pages, with name, state and picture, and MUST be able to filter by name, state, product type and SKU.
- **FR-002**: Staff MUST be able to add a product with options and variants, and to make all combinations with one click and remove some.
- **FR-003**: Staff MUST be able to edit all that the catalog allows to edit here: texts, options, variants and attributes, each attribute with a field that fits its type.
- **FR-004**: Staff MUST be able to upload images, put them in order, give them a text, and remove them.
- **FR-005**: Staff MUST be able to make a product active, a draft or archived. The page MUST say what is missing for selling it.
- **FR-006**: Saving MUST send only what has changed, with the version that was read.
- **FR-007**: The pages MUST be in the module `catalog`, and MUST use only W2.
- **FR-008**: The list and the page of a product MUST have places for columns, filters, panels, fields and actions of other modules.
- **FR-009**: An example module with one part of each kind MUST be tested with every change.

### Key Entities

- **Product page**: the place where a product is edited.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: Somebody new adds a product with six variants and an image in less than 3 minutes.
- **SC-002**: The list and a product with 1,000 variants can be used within 1 second, in a shop with 100,000 products.

## Assumptions

- Adding product types and attributes themselves is a later page. Until then, the API does it.
- Which variants an image belongs to, and its text in other languages, are not on this page yet.
- An image is saved at once, and all other changes with one button.
- Prices, stock, categories, markets and other languages are parts of their own modules in later specs. They come into the places of these pages.
