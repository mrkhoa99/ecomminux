# Feature Specification: Product index

**Feature Branch**: `025-product-index`

**Created**: 2026-12-26

**Status**: Written without separate approval. The maintainer asked for the work to go on

**Map code**: X1. **Needs**: C2 (attributes), C3 (categories), C4 (markets), C5 (special values), F16 (indexing engine)

**Input**: User description: "An edited product is updated in the index without a rebuild."

## User Scenarios & Testing *(mandatory)*

To show a list of products in one channel and one language, a shop must combine many things: is the product active, does
the channel offer it, which name counts there, in which categories is it, and which values does it have? Doing this for
every shopper and every page is slow.

With this spec, the shop keeps the answer ready for each product, channel and language: the **product index**. After an
edit, only the changed products are written again. Shoppers search and filter in it later, with X3 Search and filters.

The users of this spec are staff, and developers of later modules.

### User Story 1 - An edited product is soon right (Priority: P1)

Staff rename a product, archive it, or take it out of a channel. A moment later, the index has it.

**Why this priority**: this is the promise of the spec.

**Independent Test**: edit a product in every way, and read it from the index.

**Acceptance Scenarios**:

1. **Given** an active product that a channel offers, **When** the index is read, **Then** it has the product with the name and attribute values for each channel and language, its variants for sale, and its categories.
2. **Given** an edit of the product, its offers, its special values or its categories, **When** it is saved, **Then** the index has it within two seconds.
3. **Given** a product that is archived, a draft, offered nowhere, or has no variant for sale, **When** the index is read, **Then** the product is not there.
4. **Given** an attribute that is not public, **When** the index is read, **Then** its values are nowhere in it.

---

### User Story 2 - A change of something else reaches its products (Priority: P1)

Staff hide a category, open a new channel, or make an attribute public. They touch no product, but many products look
different afterwards.

**Why this priority**: otherwise, the index is wrong until somebody notices it.

**Independent Test**: random changes of everything. Afterwards, the index is equal to one that is built from the beginning.

**Acceptance Scenarios**:

1. **Given** a category that is hidden, moved into another one, or deleted, **When** the index follows, **Then** its products are found in the right categories, also those of categories inside it.
2. **Given** a new channel, a new language, or a market that begins to offer all products, **When** the index follows, **Then** the products are there.
3. **Given** a change that no shopper can see, such as another name for a category, **When** it is saved, **Then** no product is written again.

---

### User Story 3 - See what the index has (Priority: P2)

A customer cannot find a product. Staff look at what the index has about it.

**Why this priority**: without this, a wrong index cannot be told from a wrong setting.

**Independent Test**: read products over HTTP before and after changes.

**Acceptance Scenarios**:

1. **Given** a product in the index, **When** staff ask for it, **Then** they get everything that the index has about it.
2. **Given** a product that is not there, or an index that is not ready, **When** staff ask, **Then** the answer says which of the two it is.

### Edge Cases

- A closed market or channel: the index has its products already, so that everything is there when it opens. Those who read the index check whether the channel is open.
- A shop without languages has one entry for each channel. The first language replaces it.
- A shop without channels has an empty index, which is ready.
- A product is taken out of a category while the index is being built again: both copies lose it.
- A module with a delivery kind is taken out of the project: the variants stay until the index is built again.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The index MUST have each product that is active, has a variant for sale, and is offered in at least one channel. It MUST NOT have any other product.
- **FR-002**: For each channel that offers the product, and each language, it MUST have the name and the values of attributes that count there.
- **FR-003**: It MUST have the variants for sale with their SKU, options and attribute values.
- **FR-004**: It MUST have the categories in which shoppers find the product, also those above them, and the place that staff chose in each one.
- **FR-005**: It MUST NOT have values of attributes that are not public or that are archived, or categories that shoppers cannot see.
- **FR-006**: A change MUST reach the index without a rebuild, whether it is a change of the product or of something that it uses.
- **FR-007**: A change that has no effect on the index MUST NOT cause work for products that use the changed record.
- **FR-008**: Staff with the permission to see products MUST be able to read what the index has about one.
- **FR-009**: The index MUST get everything from the catalog through its public interface.

### Key Entities

- **Look**: the name and values of a product in one channel and one language.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: After an edit of one product, the index has it within 2 seconds, in a shop with 20,000 products, 4 channels and 2 languages.
- **SC-002**: After thousands of random changes, the index is equal to one that is built from the beginning.
- **SC-003**: After a category with 10,000 products is hidden, the index is right within 30 seconds.

## Assumptions

- Search, filters, sorting and the requests of shoppers are the subject of X3. The index gets what they need there, such as words for searching.
- Prices come with P4, and stock later.
- Images are not in the index. A page of a list looks them up for the products that it shows.
- Descriptions are not in the index, because no list shows them.
