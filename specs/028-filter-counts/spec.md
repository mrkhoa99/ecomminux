# Feature Specification: Filter counts

**Feature Branch**: `028-filter-counts`

**Created**: 2026-12-27

**Status**: Written without separate approval. The maintainer asked for this

**Map code**: X5. **Needs**: X3 (search and filters)

**Input**: User description: "A shopper sees which values can be chosen, and how many products each one has."

## User Scenarios & Testing *(mandatory)*

Since X3, a shopper can filter a list. But the storefront does not know which filters make sense for it: sofas have a material and a
width, and shirts have a size. With this spec, a storefront asks for the filters of a list, and shows them beside it.

The users of this spec are shoppers, through a storefront, an app or an agent.

### User Story 1 - See what can be chosen (Priority: P1)

A shopper opens the category "Shirts" and sees "Size: M (12), L (7)" and "Material: Cotton (15)".

**Why this priority**: without it, a storefront must guess the filters.

**Independent Test**: ask for the filters of a list, and count the products by hand.

**Acceptance Scenarios**:

1. **Given** a list from X3, **When** a visitor asks for its filters with the same fields, **Then** they get the number of all its products, and each value that at least one of them has, with the number of those products.
2. **Given** a product with three variants in size M, **When** its values are counted, **Then** it counts once for M.
3. **Given** a number or a date, **When** a visitor asks, **Then** they get the smallest and the largest value, and no single values.
4. **Given** an attribute that is not public or is archived, or a closed channel, **When** a visitor asks, **Then** nothing of it is in the answer, also right after staff changed it.

---

### User Story 2 - Choose more than one value (Priority: P1)

A shopper has chosen red, and wants to see how many blue shirts there are too.

**Why this priority**: otherwise, blue disappears as soon as red is chosen.

**Independent Test**: random products and requests. The answer is equal to that of a slow and simple program.

**Acceptance Scenarios**:

1. **Given** some filters, **When** the values of one attribute or option are counted, **Then** its own filter does not count, but all others do.
2. **Given** any value in the answer, **When** a visitor chooses it instead of the others of the same attribute or option, **Then** the list has exactly as many products as the answer said.
3. **Given** the filter size M, **When** a product has M only in blue and red only in L, **Then** it does not count for red.

---

### User Story 3 - Read them in my language (Priority: P2)

A French shopper sees "Taille" and "Coton".

**Why this priority**: a storefront could also find the names elsewhere, with more requests.

**Independent Test**: ask in both languages of a shop.

**Acceptance Scenarios**:

1. **Given** translated labels, **When** a visitor asks in a language, **Then** each attribute, choice, option and value has its name in it, and otherwise in the main language.
2. **Given** a value in the answer, **When** a client puts it into a filter, **Then** it is understood in every language.

### Edge Cases

- Nothing is found: the number is 0, and there are no values.
- An option whose value is written `Red` in one product and `red` in another is one value, as in a filter.
- Thousands of different values for an option, such as names on cups: the 100 most common ones, and a sign that there are more.
- Free texts are not there, because they cannot be filters.
- The index is being built: the answer says that the client should try again later.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Everybody MUST be able to read the filters of a list in an open channel, without an access key, with the same fields as for the list.
- **FR-002**: The answer MUST have the number of products in the list.
- **FR-003**: For yes or no, choices and options, the answer MUST have each value that products have, with their number.
- **FR-004**: For numbers and dates, the answer MUST have the smallest and the largest value.
- **FR-005**: The filter for an attribute or option MUST NOT count for its own values, and all others MUST.
- **FR-006**: Nobody MUST be able to learn through the answer that a closed channel, a private attribute, a hidden category or a draft exists.
- **FR-007**: Names MUST be in the wanted language. The codes and values for a filter MUST be there too.
- **FR-008**: Choices MUST be in the order of staff, and values of options with the most common first.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: In a shop with 200,000 products, 4 channels and 2 languages, the filters of a category with 5,000 products take at most 300 ms in 95 of 100 requests, also with filters chosen.
- **SC-002**: The slowest request that a visitor can make there takes less than 3 seconds.
- **SC-003**: For 1,000 random requests, the answer is the same as that of a slow and simple program.

## Assumptions

- A storefront asks for the list and its filters at the same time, and shows the list first. So the list stays as fast as it is.
- A value that no product has is not in the answer. A client knows itself which filters a shopper has chosen.
- Prices are not here before P4. Categories to choose from are in the category tree.
- Answers are not kept. That is the subject of X4 Response cache.
- Staff cannot choose which attributes are filters, or their order. All public ones are, in the order in which staff added them.
- A limit for the number of requests is the subject of F20.
