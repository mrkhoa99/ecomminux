# Feature Specification: Product types

**Feature Branch**: `014-product-types`

**Created**: 2026-12-25

**Status**: Approved

**Map code**: C10. **Needs**: C2 (custom attributes)

**Input**: User description: "Staff can make a type, such as 'Shoes', that gives its options and attributes to new products."

## User Scenarios & Testing *(mandatory)*

A shop with shoes and wine has the attributes "sole" and "alcohol". Without types, every product can have both, and if
"alcohol" is required, no shoe can go on sale.

A **product type** is a kind of product that staff define, such as "Shoes". It says which attributes its products have, and
prepares the options and the delivery of new ones. Nobody has to write code for it.

### User Story 1 - Make a type (Priority: P1)

A staff member makes the type "Shoes" with the attributes sole and material, and the option size from 36 to 46.

**Why this priority**: the other stories need a type.

**Independent Test**: make types with good and bad input, and read the list.

**Acceptance Scenarios**:

1. **Given** the attributes sole and material, **When** a staff member makes the type "Shoes" with them, **Then** products can use it at once.
2. **Given** a type with a name that is already used, an attribute that does not exist and an option with the same value twice, **When** it is saved, **Then** nothing is saved, and the answer names all three problems.
3. **Given** a caller who may only edit products, **When** they make a type, **Then** they are refused.

---

### User Story 2 - Create products of a type (Priority: P1)

A staff member creates a new shoe. The option size is already there, and the only fields to fill in are those of shoes.

**Why this priority**: this is the goal of the spec.

**Independent Test**: create and edit products with and without a type, with good and bad values.

**Acceptance Scenarios**:

1. **Given** the type "Shoes", **When** a product is created with it and without options, **Then** it has the options of the type, and its variants have the delivery of the type.
2. **Given** a shoe, **When** somebody sets the attribute alcohol, **Then** it is refused, because shoes do not have it.
3. **Given** the required attribute alcohol, **When** a shoe without it is made active, **Then** this is accepted. A wine without it is refused.
4. **Given** a product without a type, **When** it is given the type "Shoes" but still has a value for alcohol, **Then** it is refused, and the answer names alcohol. **When** the same request also removes that value, **Then** it is accepted.

---

### User Story 3 - Change or retire a type (Priority: P2)

A year later, "Shoes" gets the attribute "waterproof", and the type "Hats" is no longer needed.

**Why this priority**: the first two stories are useful without it.

**Independent Test**: change types that have products, then archive and restore one.

**Acceptance Scenarios**:

1. **Given** a type with products, **When** it gets a new attribute, **Then** all of its products can use it at once.
2. **Given** shoes with a value for sole, **When** a staff member takes sole out of the type, **Then** it is refused, and the answer says how many products have a value.
3. **Given** a type, **When** its options or delivery change, **Then** only new products get them. The others stay the same.
4. **Given** an archived type, **When** somebody creates a product with it, **Then** it is refused. Its existing products stay the same and can still be edited.

### Edge Cases

- A product gets a value for sole while somebody takes sole out of its type: one of the two is refused.
- A product without a type: every attribute can be used, as before.
- A product of a type has a value of an archived attribute, and gets another type without it: it is refused, and the answer names the attribute. Otherwise, the value would come back in the wrong type.
- An active product gets a type with a required attribute that it does not have: it is refused.
- An active product of a type that gets a required attribute later: it stays on sale, as with other required attributes (C2).
- The delivery of a type comes from a module that was removed: new variants without their own delivery are refused, and the answer names the field.
- Two callers make a type with the same name at the same moment: one is refused.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Staff MUST be able to make a type while the shop runs. It has a name, a list of attributes, options with their values, and a delivery kind.
- **FR-002**: A product MUST be able to have one type or none. It can be given or changed later, but not taken away.
- **FR-003**: A product with a type MUST have values only for attributes of that type, whatever callers do at the same moment. A product without a type can use all attributes.
- **FR-004**: A required attribute MUST count only for products whose type has it, and for products without a type.
- **FR-005**: A new product without options MUST get those of its type. New variants without a delivery MUST get that of the type.
- **FR-006**: A type MUST be changeable. Taking out an attribute MUST be refused while products of the type have a value for it, and the answer MUST say how many. Options and delivery MUST NOT change existing products.
- **FR-007**: A type can be archived and restored, but MUST NOT be deleted. An archived type MUST NOT be given to a product, but its products stay the same.
- **FR-008**: An edit of a type MUST be refused if it has changed since the caller read it. All problems of a request MUST be named together.
- **FR-009**: Managing types MUST need the same permission as managing attributes. Reading them needs the one to read products.
- **FR-010**: The type MUST be part of the product: it is shown with it, counts for its version, and other modules see it in their hooks. The list of products MUST be able to show only those of one type.

### Key Entities

- **Product type**: a kind of product that staff define. It has a name, attributes, options, a delivery kind, and is in use or archived.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A staff member makes a type and a first product with its options after two requests, without a restart.
- **SC-002**: While 10 callers save 1,000 products of a type, attributes are added to it and taken out. At the end, no product has a value that its type does not have.
- **SC-003**: With 100,000 products of one type, taking out an attribute is accepted or refused in less than 5 seconds, and reading a page of its products takes less than 50 milliseconds.

## Assumptions

- A type is not a delivery kind (C1). A delivery kind changes what the platform does, and needs a module. A type only decides which fields a product has.
- A type gives its options once, when the product is created. Afterwards, the product has its own.
- Whether an attribute is required belongs to the attribute, not to the type.
- A type has no parent. "Boots" and "Sandals" are two types, or one type with a category for each (C3).
- A shop can have up to 500 types.
- The options of a type have the same limits as those of a product (C1).
