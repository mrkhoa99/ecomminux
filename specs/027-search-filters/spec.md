# Feature Specification: Search and filters

**Feature Branch**: `027-search-filters`

**Created**: 2026-12-26

**Status**: Written without separate approval. The maintainer asked for this

**Map code**: X3. **Needs**: X1 (product index), F9 (HTTP API rules)

**Input**: User description: "A shopper can search, filter, sort and page."

## User Scenarios & Testing *(mandatory)*

The product index knows how every product looks in every channel and language. So far, only staff can read it, one product at
a time. With this spec, a storefront gets lists of products from it: those of a category, those with some words in their name,
or those with a certain size and colour.

The users of this spec are shoppers, through a storefront, an app or an agent. All of them use the same request.

### User Story 1 - Find products (Priority: P1)

A shopper opens the category "Sofas", or types "canape rouge".

**Why this priority**: without a list, nobody can shop.

**Independent Test**: ask for lists as a visitor, in open and closed channels, and compare them with the products of the shop.

**Acceptance Scenarios**:

1. **Given** an open channel, **When** a visitor asks for its products, **Then** they get those that it offers, with the name in the wanted language and the main image, and no others.
2. **Given** a channel that is closed, whose market is closed, or that does not exist, **When** a visitor asks for its products, **Then** the answer is the same in all three cases: there is no such channel. This is true from the moment of closing.
3. **Given** a category, **When** a visitor asks for its products, **Then** they also get those of the categories inside it. A hidden category has none.
4. **Given** some words, **When** a visitor searches, **Then** they get the products for which each word is the beginning of a word in the name or in an SKU. Capital letters and accents make no difference.

---

### User Story 2 - Filter (Priority: P1)

A shopper wants a red sofa in leather that is at most 200 cm wide.

**Why this priority**: a large category is useless without it.

**Independent Test**: random products and random filters. The answer is equal to that of a slow and simple program.

**Acceptance Scenarios**:

1. **Given** several values for one attribute or option, **When** a visitor filters, **Then** a product needs one of them. **Given** filters for different ones, **Then** it needs all of them.
2. **Given** a filter for size M and one for red, **When** a product has M only in blue and red only in L, **Then** it is not in the list, because nobody could buy it.
3. **Given** a number or a date, **When** a visitor filters from one value to another, **Then** both ends belong to it.
4. **Given** an attribute that is not public or is archived, **When** a visitor filters by it, **Then** the answer is the same as for one that does not exist, also right after staff made it private.

---

### User Story 3 - Sort and page (Priority: P2)

A shopper sorts by name and scrolls down.

**Why this priority**: the first page already helps.

**Independent Test**: read a list page by page, also while products change.

**Acceptance Scenarios**:

1. **Given** a category, **When** nobody chooses an order, **Then** the products are in the order that staff chose, and after them those that are only in categories inside it.
2. **Given** a list, **When** a visitor chooses an order, **Then** it is by name or by the newest product.
3. **Given** a list in any order, **When** a visitor reads all pages, **Then** they get each product once, also if others are added or removed meanwhile.

### Edge Cases

- A shop without languages: the names are the normal ones, and a request that names a language is refused.
- Words without any letter or digit, such as `--`, find nothing. An empty text is the same as no words.
- A choice that no product has gives an empty list, and no error, so that old links go on working.
- The index is being built for the first time, or for this version of the platform: the answer says that the client should try again later.
- A product disappears from the lists up to two seconds after the edit, as in X1. A closed channel is closed at once.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Everybody MUST be able to read the products of an open channel, without an access key.
- **FR-002**: Nobody MUST be able to learn through a list that a closed channel, a private attribute, a hidden category or a draft exists.
- **FR-003**: Each product in a list MUST have its ID, its name in the wanted language, and its main image.
- **FR-004**: A visitor MUST be able to limit a list to a category, with everything inside it.
- **FR-005**: A visitor MUST be able to search for words in names and SKUs, without regard to capital letters and accents.
- **FR-006**: A visitor MUST be able to filter by options, and by public attributes of the kinds number, date, yes or no, and choice. The filters for variants MUST all be true for one variant for sale.
- **FR-007**: A visitor MUST be able to sort by the order of staff, by name, and by the newest product.
- **FR-008**: Reading all pages MUST give each product once, if it does not change meanwhile.
- **FR-009**: A mistake in a request MUST be explained, with the name of the field.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: In a shop with 200,000 products, 4 channels and 2 languages, a page of 24 products takes at most 50 ms in 95 of 100 requests of a usual kind: a category, words, filters, each order, and later pages.
- **SC-002**: The slowest request that a visitor can make there takes less than 2 seconds.
- **SC-003**: For 1,000 random requests, the answer is the same as that of a slow and simple program.

## Assumptions

- **How many products a list has, and how many each filter would leave**, is the subject of X5 Filter counts.
- Prices come with P4, and stock later.
- Free texts cannot be filters. Their words are not searched either, because a long text finds almost everything.
- A search has no order by how well a product matches. Every word must match, so the lists are short. A better order can come later.
- Misspelled words find nothing. Texts without spaces between words, such as Chinese, are found only from their beginning.
- Names of options and their values are in the main language in a filter, as in the answers of the catalog. A storefront shows their translations.
- A limit for the number of requests is the subject of F20, which is needed before a shop is open to the internet.
