# Feature Specification: Tagged cache

**Feature Branch**: `029-tagged-cache`

**Created**: 2026-12-27

**Status**: Written without separate approval. The maintainer asked for this

**Map code**: F15. **Needs**: F8 (background work)

**Input**: User description: "Clearing a tag removes every answer that used it, on every copy."

## User Scenarios & Testing *(mandatory)*

Some answers take long to make and are asked for all the time, such as the filters of a large category. A module can keep such an answer.
It says what the answer was made from, with **tags** such as `catalog.product:12`. When product 12 changes, the module clears that
tag, and every answer with it is gone, on every copy of the program.

The users of this spec are developers of modules, and operators of a shop. The first module that uses it comes with X4.

### User Story 1 - Keep an answer until its data changes (Priority: P1)

A developer keeps an answer with its tags, and clears a tag in the command that changes the data.

**Why this priority**: it is what a cache is for.

**Independent Test**: count how often an answer is made, before and after clearing its tags and others.

**Acceptance Scenarios**:

1. **Given** an answer that is kept, **When** somebody asks for it again, **Then** it is not made again.
2. **Given** answers with different tags, **When** a command clears one tag, **Then** exactly the answers with this tag are gone.
3. **Given** a command that clears a tag, **When** it fails, **Then** nothing is cleared, because nothing has changed.

---

### User Story 2 - Never keep an old answer (Priority: P1)

An operator runs four copies of the program. An edit on one of them shows on all.

**Why this priority**: a wrong answer that stays is worse than a slow one.

**Independent Test**: several copies, constant edits, and lost connections. Every answer is compared with what was saved.

**Acceptance Scenarios**:

1. **Given** several copies, **When** a command that clears a tag is saved, **Then** no copy gives an answer with this tag from before, later than one second afterwards.
2. **Given** an answer that is being made from old data, **When** one of its tags is cleared meanwhile, **Then** the answer is not kept.
3. **Given** a copy that cannot reach the database, **When** a second has passed, **Then** it gives no kept answer until it knows what was cleared meanwhile.

---

### User Story 3 - Stay healthy under load (Priority: P2)

A thousand shoppers open a page at the moment when its answer was cleared.

**Why this priority**: without it, the cache helps least when it is needed most.

**Independent Test**: many requests at the same time, and more answers than fit.

**Acceptance Scenarios**:

1. **Given** an answer that is not kept, **When** many ask for it on one copy at the same time, **Then** it is made once, and all get it.
2. **Given** a limit for the storage, **When** more answers come, **Then** those that nobody asked for the longest time make room.
3. **Given** a running copy, **When** an operator looks at its status, **Then** they see how many answers it keeps, how large they are, and how often they helped.

### Edge Cases

- Making an answer fails: the error is not kept, and those who waited try it themselves.
- Whoever was making the answer leaves: the next one makes it.
- An answer that is larger than a tenth of the storage is given, but not kept.
- A tag is cleared all the time: those who wait share an answer while it is less than a second old.
- The database is replaced by another one, such as after a restore: the copies forget everything.
- Two commands are saved in another order than they began: both clears arrive.
- A change concerns very many tags: the copies forget everything, which is always right.
- A copy was asleep for hours: it forgets everything, because old clears are removed.
- The cache is switched off: every answer is made, and nothing else changes.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: A module MUST be able to keep an answer under a name, with any number of tags.
- **FR-002**: A command MUST be able to clear tags. They MUST be cleared exactly if the command is saved.
- **FR-003**: One second after the command is saved, no copy may give an answer with a cleared tag that was made before.
- **FR-004**: An answer MUST NOT be kept if one of its tags was cleared while it was made.
- **FR-005**: A copy that does not know the latest clears MUST NOT give kept answers.
- **FR-006**: One copy MUST NOT make the same answer several times at once, if it can be kept.
- **FR-007**: The storage MUST have a limit that the operator can choose, also none at all.
- **FR-008**: The operator MUST see how the cache of a copy works.
- **FR-009**: The cache MUST NOT need another service than the database.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: With three copies, constant edits and connections that are cut, not one of at least 10,000 answers is older than one second.
- **SC-002**: A kept answer is given within 1 ms in 99 of 100 cases, also when 100,000 are kept.
- **SC-003**: 100 requests at the same time for an answer that is not kept make it once.

## Assumptions

- Each copy has its own answers in its memory. They are gone after a restart.
- An answer can be up to one second old. Whatever must be exact, such as a cart, stock or a price in the checkout, is never kept.
- An answer that changes with time alone, such as a price until midnight, needs an end. That comes with the first spec that needs it. Since X4, no answer is given for longer than 10 minutes.
- Copies that keep answers for browsers or a content network are part of X4.
- A shared storage such as Redis can be added later behind the same functions.
