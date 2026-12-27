# Feature Specification: Response cache

**Feature Branch**: `030-response-cache`

**Created**: 2026-12-27

**Status**: Written without separate approval. The maintainer asked for this

**Map code**: X4. **Needs**: X1 (product index), F9 (HTTP API rules), F15 (tagged cache)

**Input**: User description: "An edit clears only the pages that show that product."

## User Scenarios & Testing *(mandatory)*

Most shoppers look at the same few pages: the first pages of the large categories, and their filters. The platform now makes such a page once,
and gives it to everybody until something on it changes.

### User Story 1 - Popular pages are there at once (Priority: P1)

Many shoppers open the same list of products, or its filters. Only the first one waits until it is made.

**Why this priority**: it is what the shop feels like, and it decides how many shoppers one server can handle.

**Independent Test**: ask for the same page many times, and count how often it is made.

**Acceptance Scenarios**:

1. **Given** a list or its filters that somebody has asked for, **When** another visitor asks the same, **Then** the answer is the same and is not made again.
2. **Given** requests that differ in channel, language, category, words, filters, order, place or size of the page, **When** they come, **Then** each has its own answer.
3. **Given** a request with a mistake or for a closed channel, **When** it comes, **Then** the error is not kept.

---

### User Story 2 - An edit clears the right pages, and only those (Priority: P1)

A staff member renames a mug. The pages with the mug show the new name. The pages with sofas are not made again.

**Why this priority**: if it clears too little, shoppers see old data. If it clears too much, a busy shop has no cache.

**Independent Test**: keep many pages, edit one thing, and look which pages are made again and whether all are right.

**Acceptance Scenarios**:

1. **Given** kept pages, **When** a product gets another name or image, **Then** the pages that show it are made again, and also those that are sorted by name or searched if the product belongs there. No others are.
2. **Given** kept pages of several categories, **When** a product is added to one, leaves it, or gets another place in it, **Then** the pages of the other categories stay.
3. **Given** a change that no shopper can see, such as a private attribute, **When** it is saved, **Then** all pages stay.
4. **Given** a channel that closes, another main language, or an attribute that becomes private, **When** it is saved, **Then** the pages that this concerns are made again.
5. **Given** a rebuild of the index, **When** it is complete, **Then** all pages are made again. While it runs, they stay.

---

### User Story 3 - Browsers do not load the same page twice (Priority: P2)

A shopper goes back to a list that has not changed. The browser asks, and hears that its copy is still right.

**Why this priority**: it saves data on a phone, but the page works without it.

**Independent Test**: send the mark of an answer with the next request, before and after an edit.

**Acceptance Scenarios**:

1. **Given** an answer with a mark, **When** a client asks again with this mark, **Then** it hears "not modified", without the content.
2. **Given** that the page has changed, **When** a client asks with the old mark, **Then** it gets the new page.

### Edge Cases

- A product that a page does not show moves onto it: the page is made again.
- The last product of a list goes away: the page before it no longer says that there are more.
- During an update of the program, a copy with the old version changes something and does not know about the cache: no answer is given for longer than 10 minutes.
- An endpoint does not say what its answer depends on: that is an error, because the answer could never be cleared.
- An answer that depends on who asks: such an endpoint cannot use this, because it does not get to know the caller.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The lists of products for shoppers and their filters MUST be kept and shared by all visitors.
- **FR-002**: Every part of a request that can change the answer MUST lead to its own answer.
- **FR-003**: One second after a change is in the index, or is saved if the index does not have it, no copy of the program may give the old page.
- **FR-004**: An edit of a product MUST NOT clear pages that it cannot change: other categories, other channels, and orders and filters that do not use what was edited.
- **FR-005**: Filling an index again MUST NOT clear pages, but its completion MUST clear all pages made from it.
- **FR-006**: An endpoint whose answers are shared MUST NOT be able to use the caller, and MUST say what each answer depends on.
- **FR-007**: No kept answer may be given for longer than 10 minutes.
- **FR-008**: A shared answer MUST have a mark, with which a client can ask whether it has changed.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: After random edits of everything, not one of at least 1,000 kept pages differs from a page that is made new.
- **SC-002**: A kept page of a shop with 100,000 products is answered within 2 ms in 99 of 100 cases.
- **SC-003**: In a shop with 20 categories, another name for one product leaves the pages of the 19 others as they are.
- **SC-004**: The index follows an edit at most 25% more slowly than before.

## Assumptions

- A list can be one second older than before. X3 asked for some things at every request, such as whether a channel is open. This now also takes up to a second.
- Prices are not in these lists yet. P4 adds them, and must then say what they depend on.
- Clearing a content network, such as Cloudflare, needs a provider and is not part of this. Such a network can already ask with the mark.
