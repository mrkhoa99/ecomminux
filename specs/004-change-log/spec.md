# Feature Specification: Change Log

**Feature Branch**: `004-change-log`

**Created**: 2026-12-25

**Status**: Approved

**Map code**: F4. **Needs**: F3 (commands)

**Input**: User description: "Every command records what changed in the same save as the change itself, so search, cache, webhooks and other readers never miss a change."

## User Scenarios & Testing *(mandatory)*

The **change log** is a list of saved changes, such as "product 42 was edited". A **reader** is a part of the
platform that follows the list and does its own work, such as updating search or clearing the cache.
The users of this spec are the developers who write commands and readers, and the operators who run a shop.

### User Story 1 - Record what changed (Priority: P1)

A developer writes a command that says which records it changed. Those entries are saved with the change.

**Why this priority**: if a change can be saved without its entry, search and cache show old data and nobody knows.

**Independent Test**: run commands that succeed, fail and are killed, then compare the log with the data.

**Acceptance Scenarios**:

1. **Given** a command that edits a product, **When** it succeeds, **Then** the change and its entry become visible together.
2. **Given** a command that fails or is killed, **When** it ends, **Then** neither the change nor an entry is visible.
3. **Given** a command that uses commands from two modules, **When** it succeeds, **Then** the entries of both are in the log.
4. **Given** a command that does not say what it changed, **When** it tries to finish, **Then** it is refused, and the developer sees which command it was.

---

### User Story 2 - Follow every change (Priority: P1)

A developer writes a reader, such as one that updates search. It receives every change, even when many
commands save at once or the reader is killed.

**Why this priority**: this is the reason for the log. Everything that follows changes depends on it.

**Independent Test**: save changes from many commands at once, kill the reader several times, and compare what it received with what was saved.

**Acceptance Scenarios**:

1. **Given** a slow command that started first and a fast one that saved first, **When** a reader reads between the two saves, **Then** it still receives both changes in the end.
2. **Given** a reader that is killed during its work, **When** it starts again, **Then** it continues with the first change that it had not finished.
3. **Given** two edits of the same product, **When** a reader receives them, **Then** they arrive in the order in which they were saved.
4. **Given** two readers, **When** one is slow or stopped, **Then** the other is not delayed.
5. **Given** two running copies of the same reader, **When** changes arrive, **Then** the copies do not work on the same change at the same time.

---

### User Story 3 - Keep the log healthy (Priority: P2)

An operator can see how far behind each reader is. Old entries are removed, so the log does not grow forever.

**Why this priority**: a shop can start without it, but a stopped reader or a full disk would later become a serious problem.

**Independent Test**: stop one reader, save changes, look at the report, then remove old entries and start the reader again.

**Acceptance Scenarios**:

1. **Given** a stopped reader, **When** an operator looks at the report, **Then** it shows how many changes are waiting and how old the oldest one is.
2. **Given** entries older than the keeping time, **When** old entries are removed, **Then** newer entries stay.
3. **Given** a reader that has not finished some of the removed entries, **When** it starts again, **Then** it is told that it missed changes and must rebuild, and it does not continue silently.

### Edge Cases

- A command has nothing that readers need to know, for example because it found nothing to change: it says so, and no entry is saved.
- A command stays open for a long time: readers receive the changes of other commands meanwhile, and its own changes when it is saved.
- The shop is restored from a backup on another server: every reader is told that it must rebuild.
- A reader fails on one change again and again: it stays at that change, and the report shows it. Other readers continue.
- A reader finishes its work but is killed before that is recorded: it receives the same change again, with the same ID.
- A new reader starts on a shop with existing data: it chooses its starting point first, then loads the existing data, so no change falls between the two.
- A command is tried again after a conflict: only the entries of the successful attempt are saved.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The entries of a command MUST be saved together with its changes, or not at all.
- **FR-002**: Every command MUST record the changes that it made, or state that there is nothing to record. A command that does neither MUST fail.
- **FR-003**: An entry MUST contain a unique ID, the kind of record, the record's ID, what happened to it and when. It MUST NOT contain personal data or the changed values.
- **FR-004**: Recording entries MUST NOT make commands wait for each other when they change different records.
- **FR-005**: Every reader MUST receive every saved entry at least once, unless FR-010 applies. A reader MAY ask for only some kinds of record.
- **FR-006**: Entries about the same record MUST arrive in the order in which they were saved.
- **FR-007**: Each reader MUST have a unique name and its own saved position, and only one copy of a reader may move that position at a time.
- **FR-008**: A reader that stores its results in the shop's database MUST be able to save them together with its position, so a repeated entry has no second effect.
- **FR-009**: Operators MUST be able to see, for each reader, the number of waiting entries and the age of the oldest one.
- **FR-010**: Entries older than a set keeping time MUST be removable, also when a reader is behind. A reader that missed removed entries MUST be told so and MUST NOT continue until it is reset.

### Key Entities

- **Entry**: one saved change to one record. It says what changed, not the new values.
- **Reader**: a named part of the platform that follows the log.
- **Position**: how far a reader has finished.
- **Keeping time**: how long entries stay in the log. The default is 7 days.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: In 10,000 changes saved by 20 writers at once, with failed commands and a reader killed at least 50 times, the reader misses no saved change and receives no unsaved one.
- **SC-002**: In the same test, no two changes to the same record arrive in the wrong order.
- **SC-003**: When no other command is open, a running reader receives a change within 1 second after it is saved.
- **SC-004**: A reader that is 100,000 changes behind catches up without delaying commands or other readers.
- **SC-005**: In every test where unread entries were removed, the reader reports it.

## Assumptions

- Readers load the current data themselves when they need it. This keeps personal data out of the log, and a reader that is behind does not write old values over new ones.
- Only commands add entries. Data changed directly in the database is not in the log, and readers must then rebuild.
- Work outside the shop's database, such as sending a webhook, can happen twice. The receiver uses the entry's ID to ignore the second one.
- The log is not the audit record. Who made a change, and for whom, belongs to F7.
- This spec provides the reading and removing. Running readers in the background and handling repeated failures belong to F8, and running the removal on a schedule belongs to F14.
- Webhooks, search indexes and the cache are separate specs that use this log.
