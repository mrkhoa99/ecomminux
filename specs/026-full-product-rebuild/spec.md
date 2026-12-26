# Feature Specification: Full product rebuild

**Feature Branch**: `026-full-product-rebuild`

**Created**: 2026-12-26

**Status**: Written without separate approval. The maintainer asked for the work to go on

**Map code**: X2. **Needs**: X1 (product index)

**Input**: User description: "A rebuild of a large catalog finishes while shoppers read and staff edit."

## User Scenarios & Testing *(mandatory)*

Sometimes every product must be written again in the product index: after an update of the platform, when an operator asks for
it, or when staff add a channel or a language. In a small shop, nobody notices. In a shop with hundreds of thousands of
products, it takes a while, and work goes on meanwhile.

A first measurement with 200,000 products showed what is good already, and what is not:

- A rebuild takes half a minute, and edits still arrive in the index.
- After a **new channel**, no other edit arrived for 26 seconds.
- Right after a rebuild, a page of a large category took **166 ms** instead of less than 1 ms, because the database knew
  nothing about the new copy yet.

### User Story 1 - Edits do not wait (Priority: P1)

Staff add a channel, and the platform prepares all products for it. Somebody else corrects a name. The new name is in the
index at once, not after all others.

**Why this priority**: staff correct mistakes that shoppers see.

**Independent Test**: add a channel to a shop with 200,000 products, and edit products meanwhile.

**Acceptance Scenarios**:

1. **Given** a change that concerns all products, **When** staff edit one product, **Then** the edit is in the index within two seconds.
2. **Given** a product that still waits for the large change, **When** staff edit it, **Then** the index has both.
3. **Given** a worker that is stopped in the middle, **When** another one starts, **Then** it goes on, and no product is forgotten.

---

### User Story 2 - Shoppers notice nothing (Priority: P1)

An operator starts a rebuild during the day. Lists stay as fast as before: during it, in the moment of the change to the new
copy, and afterwards.

**Why this priority**: this is the promise of the spec.

**Independent Test**: read a page of a large category all the time, during a rebuild.

**Acceptance Scenarios**:

1. **Given** a rebuild, **When** shoppers read, **Then** each read is complete and fast.
2. **Given** the end of a rebuild, **When** the first shopper reads the new copy, **Then** it is as fast as the old one.

---

### User Story 3 - See how much is left (Priority: P2)

An operator sees how many products still wait to be written.

**Why this priority**: without this, a long wait looks like a fault.

**Independent Test**: look at the status during a large change.

**Acceptance Scenarios**:

1. **Given** a change that concerns many products, **When** an operator looks at the status, **Then** it shows how many are left.

### Edge Cases

- Two large changes, one after the other: each product is written with both. It waits only once.
- A large change during a rebuild: both copies get it.
- A large change before the index was ever complete: the first build has it anyway.
- A hidden category with 100,000 products is a large change too.
- A backup reads the index for an hour, or the database cleans it up: a rebuild waits until it is over, and edits do not.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: If changes concern many records, the platform MUST write them in parts, and look for new changes before each part.
- **FR-002**: The changed records themselves MUST come before the others that a change concerns.
- **FR-003**: Records that wait MUST survive a crash, and MUST be written with the data of the moment.
- **FR-004**: Before readers get a new copy, the database MUST know enough about it to read it in the best way.
- **FR-005**: Operators MUST see how many records wait.
- **FR-006**: This MUST work for every index, not only for the product index.
- **FR-007**: If somebody else needs a table of the index for long, a rebuild MUST wait for it without stopping edits.

### Key Entities

- **Waiting record**: a record that a change concerns, and that is not written yet.

## Success Criteria *(mandatory)*

### Measurable Outcomes

With 200,000 products, 4 channels and 2 languages on a laptop:

- **SC-001**: A rebuild is over within 2 minutes while shoppers read and staff edit.
- **SC-002**: An edit is in the index within 2 seconds, also during a rebuild and during a change that concerns all products.
- **SC-003**: The first page of a category with 100,000 products is read within 50 ms at every moment.

## Assumptions

- One worker builds the index alone. More at once would be faster, but they could overtake each other. The result above does
  not need it.
- The index needs twice its storage, as before.
