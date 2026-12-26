# Feature Specification: Indexing engine

**Feature Branch**: `024-indexing-engine`

**Created**: 2026-12-26

**Status**: Written without separate approval. The maintainer asked for the work to go on

**Map code**: F16. **Needs**: F4 (change log), F8 (background worker)

**Input**: User description: "An index follows the change log, and can be rebuilt while it is read."

## User Scenarios & Testing *(mandatory)*

An **index** is a copy of data in a form that is fast to read, such as all products with their categories and names in one
table for searching. It must follow every change. From time to time it must also be built again from the beginning: when a
new version of the program needs other data in it, or when something went wrong.

In many shops, a rebuild means that shoppers see an empty or half-filled category for minutes. This spec gives modules
an engine that builds the new index next to the old one. Readers use the old one until the new one is complete.

The first index is X1 Product index. The users of this spec are module developers and operators.

### User Story 1 - Keep an index up to date (Priority: P1)

A developer says what belongs into the index and how a record is written. The platform builds it at the first start, and
writes each changed record again.

**Why this priority**: this is the everyday work of an index.

**Independent Test**: a sample module with an index. Change records in every way, and compare the index with the records.

**Acceptance Scenarios**:

1. **Given** a shop with records and a new index, **When** the worker starts, **Then** the index gets all of them. Until then, reading it says that it is not ready.
2. **Given** a complete index, **When** a record is added, changed or removed, **Then** the index has it within a second or two.
3. **Given** a change that concerns many records, such as a new name for a category, **When** the module names these records, **Then** all of them are written again.

---

### User Story 2 - Build it again while it is read (Priority: P1)

A new version of the program needs another field in the index. It starts, and the index is built again. Shoppers notice
nothing.

**Why this priority**: this is the promise of the spec.

**Independent Test**: read the index all the time during a rebuild, while records change, and check every answer.

**Acceptance Scenarios**:

1. **Given** an index that is being built again, **When** somebody reads it, **Then** the answer is complete and has the latest changes.
2. **Given** a program with a higher version of the index, **When** it starts, **Then** the index is built again without a command.
3. **Given** an old and a new program at the same time, as during an update, **When** both have workers, **Then** the index is built once, and the old one does not undo it.
4. **Given** an operator who does not trust the index, **When** they ask for a rebuild, **Then** it starts within a few seconds after the last one has ended, but not sooner than a minute.

---

### User Story 3 - Survive a crash, and see how far it is (Priority: P2)

A server is switched off after half of a rebuild of 100,000 products.

**Why this priority**: a rebuild that starts again after every crash may never end.

**Independent Test**: kill workers during rebuilds with changes, and compare the index with the records.

**Acceptance Scenarios**:

1. **Given** a worker that is killed during a rebuild, **When** another one goes on, **Then** it continues where the first one stopped, and the result has every change.
2. **Given** a rebuild, **When** the operator looks at the status, **Then** they see that it runs, since when, and how many records are written.

### Edge Cases

- A worker loses its connection, another one takes over, and the first one is still writing: its writes are refused.
- Changes were missed, because no worker ran for more than a week: the index is built again, and the old one is read meanwhile.
- The program goes back to an older version: its worker leaves the index alone, until an operator asks for a rebuild.
- The code of an index has a mistake and fails: it is tried again with longer pauses, and the old index is read meanwhile.
- An index is empty, because there are no records: it is ready.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: A module MUST be able to declare an index with a name, a version, the kinds of changes it follows, which records exist, and how to write some of them.
- **FR-002**: The platform MUST run the work of an index on one worker at a time. Another one MUST take over after a crash.
- **FR-003**: Each index MUST have two places. Readers MUST use the one that was completed last. If there is none, they MUST get an error that says to try again later.
- **FR-004**: A rebuild MUST fill the other place, and readers MUST change to it in one moment. During the rebuild, changes MUST go to both.
- **FR-005**: The version of an index that goes up, missed changes, other kinds, and the command of an operator MUST each start a rebuild.
- **FR-006**: A program with a lower version MUST NOT change the index, unless an operator asks for a rebuild.
- **FR-007**: A rebuild MUST continue after a crash where it stopped.
- **FR-008**: A worker that has lost its index to another one MUST NOT change it any more.
- **FR-009**: The place that readers have just left MUST stay as it is for a minute, for reads that have already begun.
- **FR-010**: Operators MUST be able to see the state, the version and the progress of each index.

### Key Entities

- **Index**: a copy of records for fast reading, with a name and a version.
- **Place**: one of the two copies, with the number 0 or 1.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: During 5 rebuilds with changes all the time, not one of thousands of reads misses a record or has one that was removed more than 2 seconds before.
- **SC-002**: After 20 kills of workers during rebuilds and changes, the index is equal to the records.
- **SC-003**: The engine itself adds less than 5 ms for each step of 500 records, and less than 1 ms for each read.

## Assumptions

- Both places need storage, so an index needs twice its size.
- One worker builds an index alone. Whether that is fast enough for a large catalog is the subject of X2 Full product rebuild.
- The index is in PostgreSQL. A search engine outside the shop can come later, as a replaceable service.
