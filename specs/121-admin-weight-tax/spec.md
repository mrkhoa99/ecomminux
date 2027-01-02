# Feature Specification: Weight and tax class of a product in the admin

**Created**: 2027-01-02

**Status**: Building

**Map code**: W13. **Needs**: W3 (products in the admin), W12 (tax and shipping in the admin), T1 (tax), S1 (shipping)

**Input**: "Spec and build product weight and tax class, plus an empty-shop-to-first-order test". The API can do both. Only the pages are missing, and nothing proves yet that a new shop needs no API.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Weights (Priority: P1)

**Independent Test**: a product with three variants gets its weights, and a shipping method with prices by weight is offered for it.

**Acceptance Scenarios**:

1. **Given** a product, **When** staff open it, **Then** they see the weight of each variant, and where there is none.
2. **Given** many variants, **When** staff enter one weight for all, **Then** it is in every field, and they can still change single ones before they save.
3. **Given** a text that is no number of grams, such as `1.5 kg`, **When** staff save, **Then** the problem is at this line, nothing is saved, and what was written stays.
4. **Given** a weight, **When** staff empty its field and save, **Then** the variant has no weight, and not zero.

### User Story 2 - Tax class (Priority: P1)

**Independent Test**: a book gets the class `books`, which one of two countries has.

**Acceptance Scenarios**:

1. **Given** a product that nobody has given a class, **When** staff open it, **Then** its class is `standard`.
2. **Given** a country with a rate for `books`, **When** staff give this class to a product, **Then** the page says which countries have no rate for it now and take their standard rate.
3. **Given** only standard rates, **When** staff open a product, **Then** the page says where to add a class, and there is nothing to choose.

### User Story 3 - From an empty shop to the first order (Priority: P1)

**Independent Test**: this story is a test. It begins with an empty database, and staff use only the admin.

**Acceptance Scenarios**:

1. **Given** a new shop and the code of its first owner, **When** the owner sets up everything in the admin, with a shipping price by weight and a product with a tax class of its own, **Then** a guest can order, and pays the amount that was calculated by hand.
2. **Given** this order, **When** the owner opens it in the admin, **Then** it is confirmed, with the same amounts and an invoice.

### Edge Cases

- **Something that is not shipped**, such as a download, needs no weight. The page says so and has no field for it.
- **A class that has gone from all countries** stays at its product, and the page says that the standard rates count.
- **A class that begins later** takes the standard rate until then.
- **Somebody else saves meanwhile:** only the weights that were changed are sent, so those of other variants stay. For the same one, the last one counts, because the API has no versions here.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Weights MUST belong to the module `shipping`, and tax classes to `tax`. The page of a product gets both through its place.
- **FR-002**: Each page, part and button MUST need the permission of its request: `shipping.view`, `shipping.edit`, `tax.view`, `tax.edit`.
- **FR-003**: "No weight" MUST never look like zero, and a text that is no weight MUST never take a weight away.
- **FR-004**: All changed weights of a product MUST be saved together, or none.
- **FR-005**: Staff MUST choose a tax class from those that a country has, and never write it.
- **FR-006**: The test of story 3 MUST set up the shop with the admin only, in a database of its own. Only the guest uses the API, because shoppers do not use the admin.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: The test of story 3 runs for each change, and fails if a step of the set-up is missing in the admin.
- **SC-002**: `npm run look` measures no problem on the new page, and on the page of a product with the new parts.

## Assumptions

- Weights and classes of many products at once stay in the API.
- The names of variants and how they are delivered need `catalog.view`. Staff have it, because they come from the product.
- The first owner is added with the program, as for every shop. This is no step of the admin.
