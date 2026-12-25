# Feature Specification: Products and variants

**Feature Branch**: `010-products`

**Created**: 2026-12-25

**Status**: Approved

**Map code**: C1. **Needs**: F4 (change log), F6 (permissions), F9 (HTTP API rules), F11 (hooks)

**Input**: User description: "Staff can create, edit and archive a product with variants."

## User Scenarios & Testing *(mandatory)*

A shop sells a T-shirt in three sizes and two colours. Shoppers see one **product**. What they buy, and what the shop
counts and ships, is one **variant**: "T-shirt, M, blue". Size and colour are the **options** of the product, and M and
blue are **values** of these options.

Not everything is shipped. Each variant has a **delivery kind**, which says how the buyer gets it: `shipped`, such as a
T-shirt, or `virtual`, such as a repair. This covers the product types that Magento users know:

| In Magento | Here |
|---|---|
| Simple | A product with one variant |
| Configurable | A product with several variants |
| Virtual | A variant with the kind `virtual` |
| Downloadable | A variant with the kind `download`, which C8 adds |
| Bundle | C9 |
| A custom type | A module adds its own delivery kind. Types that staff make without a developer, such as "Shoes", are C10 |

This is the first real shop module. Its users are staff who look after the catalog, and the apps and agents that work
for them. Shoppers do not see products yet: markets (C4) and the product index (X1) come later.

### User Story 1 - Create a product with variants (Priority: P1)

A staff member adds a T-shirt with its sizes and colours. Each variant gets its own **SKU**, the code that the shop
uses for it in the warehouse and on orders.

**Why this priority**: prices, stock, carts and orders all need a variant.

**Independent Test**: create a product with variants and one without options, then read both and find them in the list.

**Acceptance Scenarios**:

1. **Given** a name, the options size and colour, and six variants, **When** the product is created, **Then** the product, its options and all six variants are saved together, and the product is a draft.
2. **Given** a book without options, **When** it is created with one SKU, **Then** it has exactly one variant.
3. **Given** a product with an empty name, a SKU that another product uses, and two variants that are both "M, blue", **When** it is created, **Then** nothing is saved, and the answer names all three problems and where they are.
4. **Given** several products, **When** a caller who may read the catalog asks for the list, **Then** they get it in pages, and can limit it to a state or look up one SKU.
5. **Given** a language course that is sold as a printed book or as an online lesson, **When** it is created with a `shipped` and a `virtual` variant, **Then** one product has both.
6. **Given** a module that adds the delivery kind "gift card", **When** a product with a variant of this kind is created, **Then** it is saved, and the catalog module is not changed.

---

### User Story 2 - Edit a product safely (Priority: P1)

A staff member corrects a name while an agent improves the description of the same product. Neither may undo the work of
the other without noticing.

**Why this priority**: a product is edited many more times than it is created, and lost edits are hard to find.

**Independent Test**: read a product twice, save an edit from each copy, and see that the second one is refused.

**Acceptance Scenarios**:

1. **Given** a product, **When** its name is edited, **Then** only the name changes, and the changed product appears in the change log and the audit record.
2. **Given** two callers who have read the same product, **When** both save an edit, **Then** the first is saved, and the second is refused with the advice to read the product again.
3. **Given** a T-shirt in sizes S and M, **When** a staff member adds the size L with its variants, **Then** the existing variants keep their IDs and SKUs.
4. **Given** a module that refuses products without a barcode, **When** such a product is created, edited or made active, **Then** it is refused with the reason of that module, and the catalog module is not changed.

---

### User Story 3 - Decide what is for sale (Priority: P2)

A staff member prepares a product as a draft and makes it active when it is ready. At the end of the season, they
archive it. Old orders must still be able to show it.

**Why this priority**: the first two stories are useful for preparing a catalog, but a shop cannot retire a product without this one.

**Independent Test**: take a product and a single variant through all their states, and check after each step that both can still be read.

**Acceptance Scenarios**:

1. **Given** a draft, **When** it is made active, **Then** other modules can see that it may be sold.
2. **Given** an active product, **When** it is archived, **Then** it may not be sold and is left out of the normal list, but it can still be read by its ID.
3. **Given** an archived product, **When** it is restored, **Then** it is a draft again, with the same IDs, SKUs and variants.
4. **Given** a T-shirt that is no longer made in S, **When** only the variants in S are archived, **Then** the others can still be sold.

### Edge Cases

- Two callers use the same SKU for different products at the same moment: one is saved, and the other is refused.
- A SKU differs only in upper and lower case, or in spaces around it: it is the same SKU, because people and scanners mix them up.
- A SKU belongs to an archived product: it cannot be used again, because old orders and labels still have it.
- The last variant that is not archived would be archived: this is refused for an active product. Archive the product instead.
- An option is added to a product that has variants: the caller must give each variant a value for it. Without that, the edit is refused.
- An option or value is removed while a variant uses it, also an archived one: this is refused. Renaming it is always possible.
- An archived product is edited: this is refused. Restore it first.
- A request to archive an archived product: it succeeds and changes nothing.
- A variant has a delivery kind that no module in the project offers: it is refused, and the message names the kind.
- A module with its own delivery kind is removed from the project: its variants can still be read, but may not be sold until the module is back or staff choose another kind.
- Two changes of one edit are wrong: the answer names both, and nothing is saved.
- A product has too many options, values or variants: it is refused, and the message names the limit.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: A product MUST have a name and at least one variant, and can have a description. A product, its options and its variants MUST be saved together or not at all.
- **FR-002**: A product can have up to 5 options, each with up to 200 values, and up to 1,000 variants. Every variant MUST have exactly one value for each option, and no two variants of a product may have the same values.
- **FR-003**: Every variant MUST have a SKU that no other variant in the shop has, archived ones included. A variant can also have a barcode, and has one delivery kind, which is `shipped` if the caller gives none.
- **FR-004**: Products and variants MUST have an ID that never changes and is never used again. They MUST NOT be deleted.
- **FR-005**: An edit MUST change only what the caller gives. It MUST be refused if the product, including its variants, has changed since the caller read it.
- **FR-006**: A product MUST be a draft, active or archived, and starts as a draft. A single variant can be archived and restored too. Only a variant of an active product may be sold, and only if the variant is not archived and its delivery kind is known.
- **FR-007**: Reading the catalog and editing it MUST need two different permissions. Nothing in this spec is public.
- **FR-008**: Staff, apps and agents MUST use the same commands. Callers MUST be able to read one product with all its variants, and list products in pages, by state or by SKU.
- **FR-009**: Other modules MUST be able to add delivery kinds, each with a name, a description and whether it is shipped. They MUST also be able to refuse a product before it is saved, and MUST get the product as it would be after the change.
- **FR-010**: Every change MUST appear in the change log as a change of the product. Other modules MUST be able to ask whether a variant exists, may be sold and is shipped, without reading the tables of the catalog.

### Key Entities

- **Product**: what a shopper looks at. It has a name, a description, a state, options and variants.
- **Option**: a way in which the variants differ, such as size. It has a name and values, both in an order that staff choose.
- **Variant**: what is sold, counted and shipped. It has a SKU, maybe a barcode, a delivery kind, and one value for each option.
- **Delivery kind**: how the buyer gets a variant. `shipped` and `virtual` are built in, and modules can add others.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: When 1,000 products are created at the same time with only 100 different SKUs, exactly 100 are saved, and no part of the others.
- **SC-002**: When 10 callers make 1,000 edits to the same few products at the same time, every edit that was accepted is still there at the end, and every other one was refused.
- **SC-003**: A product with 1,000 variants is created in less than 2 seconds.
- **SC-004**: In a catalog with 100,000 products, any page of the list, and a product found by its SKU, is ready in less than 50 milliseconds.
- **SC-005**: A staff member can add a product with six variants in one request.
- **SC-006**: A developer who follows the guide adds a delivery kind to a project with less than 10 lines of code, without a change to the catalog module.

## Assumptions

- **Every product has a variant, also a book without options.** Prices, stock and orders then always point to a variant, and need no second case.
- **The delivery kind belongs to the variant, not to the product.** One product can then mix them, and can get more variants later without a change of type. The admin can still offer "Simple" or "Virtual" as a start.
- **A delivery kind here says only whether something is shipped.** What else happens after payment, such as sending a gift card, is the work of the module that adds the kind, and needs orders (O2).
- Staff can change the delivery kind of a variant. Orders keep their own copy of what was bought (O1).
- **Staff write the list of variants.** Not every combination has to exist: a shop may never make a red shirt in S. Making all combinations with one click is work for the admin.
- **A SKU is required.** A shop without its own codes can use any text that is not used yet.
- These are left to other specs: prices (P1), stock (I1), images (C6), categories (C3), markets (C4), names in several languages (C5), and other data such as brand or material (C2). Weight and size for shipping come with S1 or C2.
- The web address of a product, such as `/blue-t-shirt`, is not included, and no spec in the map has it yet. It can differ by market, so it should be decided with C5.
- Downloads (C8), bundles (C9) and product types that staff make (C10) are not included.
- Staff cannot sign in before F19. Until then, apps and agents use the HTTP API, and tests name a staff member.
- The description is plain text here. Whoever shows it must treat it as text, not as part of a web page.
- The audit record shows that a product was edited, not the old and new values (F7).
- **This spec also tries out the framework.** Small faults in it are fixed in the same pull request. A larger change gets its own spec first.
