# Feature Specification: Custom attributes

**Feature Branch**: `011-custom-attributes`

**Created**: 2026-12-25

**Status**: Approved

**Map code**: C2. **Needs**: C1 (products and variants)

**Input**: User description: "Staff can add a validated attribute without a developer."

## User Scenarios & Testing *(mandatory)*

Every shop describes its products differently. A clothing shop needs "material", a wine shop needs "year" and "alcohol",
and a tool shop needs "power in watts". The platform cannot know all of these fields.

With this spec, staff add such a field themselves. It is called an **attribute**. They choose its **kind**, such as
number or choice, and its rules. From then on, the platform refuses a value that breaks the rules, whoever sends it.

An attribute is not an option (C1). An option, such as size, makes the variants of one product different, and the
shopper chooses it. An attribute only describes.

### User Story 1 - Add an attribute (Priority: P1)

A staff member adds "Material" with the choices cotton, wool and linen, and "Weight" as a number in kg that is more than 0.

**Why this priority**: nothing else in this spec works without it.

**Independent Test**: add one attribute of each kind, and read the list of attributes.

**Acceptance Scenarios**:

1. **Given** a running shop, **When** a staff member adds an attribute, **Then** products can use it at once, without a restart or a developer.
2. **Given** an attribute with a missing name, a code that is already used and a minimum above its maximum, **When** it is added, **Then** nothing is saved, and the answer names all three problems.
3. **Given** a caller who may edit products but not attributes, **When** they add an attribute, **Then** they are refused.
4. **Given** several attributes, **When** a caller who may read the catalog asks for them, **Then** they get their kinds, rules and choices, so that a program can show the right input field.

---

### User Story 2 - Fill in values (Priority: P1)

A staff member sets the material of a T-shirt. An agent reads the supplier's texts and fills in the weight of 500 products.

**Why this priority**: the values are what shoppers will later see, search and filter.

**Independent Test**: set, change and remove values of each kind, with good and bad input.

**Acceptance Scenarios**:

1. **Given** the attributes material and weight, **When** a product is created or edited with values for them, **Then** they are saved together with the other changes, and values that are not named stay as they are.
2. **Given** the weight "heavy" and the material "steel", which is not a choice, **When** a product is saved with them, **Then** nothing is saved, and the answer names both fields.
3. **Given** an attribute for variants, such as weight, **When** each size of a T-shirt gets its own value, **Then** each variant keeps its own.
4. **Given** a required attribute, **When** a product without a value for it is made active, **Then** it is refused. It can still be saved as a draft.

---

### User Story 3 - Change or retire an attribute (Priority: P2)

A year later, the shop also sells silk, and no longer needs the attribute "season".

**Why this priority**: the first two stories are useful without it, but a list of fields that can only grow becomes a mess.

**Independent Test**: change each rule while products use the attribute, then archive and restore it.

**Acceptance Scenarios**:

1. **Given** the choice "Linen", **When** it is renamed to "Flax linen", **Then** all products that use it show the new name.
2. **Given** products with the material wool, **When** a staff member removes the choice wool, **Then** it is refused, and the answer says how many products use it.
3. **Given** an attribute that is no longer needed, **When** it is archived, **Then** products no longer show it and nobody can set it. **When** it is restored, **Then** the old values are back.

### Edge Cases

- A rule becomes stricter, such as a maximum of 50 instead of 100, while products have higher values: it is refused, and the answer says how many. A less strict rule is always accepted.
- An attribute becomes required while active products have no value for it: this is accepted, and they stay on sale. Their next edit may leave it empty, but a value that is there cannot be removed while the product is active.
- An edit saves a value at the same moment as another caller removes that choice: one of the two is refused. A product never keeps a choice that does not exist.
- Two staff members edit the same attribute: the second one is refused and must read it again, as with products.
- The kind or code of an attribute is changed, or it moves from products to variants: this is refused. Add a new attribute instead.
- An archived attribute has the code that a new one wants: the new one is refused, because the old one can be restored.
- A number has more decimal places than the attribute allows: it is refused, and never rounded.
- An empty text: it removes the value, like leaving a field empty in a form.
- A value for an attribute that does not exist or is archived: it is refused, and the message names the field.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Staff MUST be able to add an attribute while the shop runs. It has a name, a code that never changes, a kind, and belongs either to products or to variants.
- **FR-002**: The kinds MUST be: text, number, yes or no, date, one choice, and several choices.
- **FR-003**: An attribute MUST be able to have rules: the longest text, the smallest and largest number and its decimal places, and whether it is required. A number can have a unit, such as kg.
- **FR-004**: Every value MUST follow the kind and rules of its attribute, whoever saves it. All wrong values MUST be named together with the other problems of the product. Numbers MUST be kept exactly.
- **FR-005**: Values MUST be part of the product: they are saved with it, count for its version, and appear in its change log entry and for the hooks of other modules.
- **FR-006**: A product without a required value MUST NOT be made active, and an active product MUST NOT lose one.
- **FR-007**: The name, the unit, the rules, and the names and order of choices MUST be changeable. A change MUST be refused if a saved value would then break a rule, or if the attribute has changed since the caller read it.
- **FR-008**: An attribute can be archived and restored, but MUST NOT be deleted. Its values MUST be kept, but MUST NOT be shown or changed while it is archived.
- **FR-009**: Managing attributes MUST need its own permission. Reading them needs the same permission as reading products.
- **FR-010**: Each attribute MUST say whether shoppers may see it. Without a choice, they may not.

### Key Entities

- **Attribute**: a field that staff add. It has a code, a name, a kind, rules, and a state: in use or archived.
- **Choice**: one of the allowed values of an attribute, such as cotton. It has a code that never changes, and a name.
- **Value**: what a product or variant has for one attribute.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A staff member adds an attribute and sets it on a product with two requests, without a restart.
- **SC-002**: While 10 callers save 1,000 products, choices are removed and limits are changed. At the end, no saved value breaks a rule.
- **SC-003**: In a shop with 100,000 products and 50 values each, a product is read or edited in less than 50 milliseconds.
- **SC-004**: In the same shop, making a rule stricter is accepted or refused in less than 5 seconds.
- **SC-005**: Every kind accepts all of its allowed values and refuses all others in a test of the limits of each rule.

## Assumptions

- **Codes are for programs, names are for people.** `material` stays the same when staff rename "Material". Filters, imports and agents can rely on it.
- A shop can have up to 500 attributes that are not archived, and up to 1,000 choices for each. A text can have up to 10,000 characters.
- There is no kind for money, because prices are P1, and none for files or images, because they are C6.
- A pattern for texts, such as "two letters and four digits", is not included. A module can check it with a hook (F11).
- **Every attribute can be used on every product.** Groups such as "Shoes have a sole" are product types (C10).
- Names and values in several languages or for each market are C5. Until then, there is one text.
- Searching and filtering by attribute is X3, and it needs the index (X1). Staff cannot filter the product list by attribute yet.
- Whether shoppers may see an attribute is only saved here. The first page that shoppers can read comes later (C4, X1).
- Weight for shipping rates (S1) can use an attribute. That spec decides which one.
- A module that needs its own fields keeps them in its own tables. It does not add attributes for staff.
- Changing the values of many products in one request is C7.
