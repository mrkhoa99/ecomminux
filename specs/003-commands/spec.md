# Feature Specification: Commands

**Feature Branch**: `003-commands`

**Created**: 2026-12-24

**Status**: Approved

**Map code**: F3. **Needs**: F1 (module setup)

**Input**: User description: "Break the core modules into small specs. This one gives every change to shop data one standard path, saved fully or not at all."

## User Scenarios & Testing *(mandatory)*

A **command** is one named change, such as "create product" or "reserve stock". The users of this spec
are developers. The storefront, admin, apps and agents all use the commands they write.

### User Story 1 - Save everything or nothing (Priority: P1)

A developer writes a command that changes several records. If any part fails, nothing is saved.

**Why this priority**: half-saved data is the most expensive kind of bug in a shop.

**Independent Test**: run a sample command that fails after its first change, and look at the data.

**Acceptance Scenarios**:

1. **Given** a command that makes two changes, **When** both succeed, **Then** both are visible together.
2. **Given** a command whose second change fails, **When** it ends, **Then** neither change is visible.
3. **Given** the program is killed during a command, **When** it starts again, **Then** none of that command's changes are visible.
4. **Given** invalid input, **When** the command is called, **Then** it is refused before any change, and every invalid field is named.
5. **Given** a command that has finished, **When** an operator looks at the records, **Then** they show its name, duration and result, and no personal data.

---

### User Story 2 - Join commands from several modules (Priority: P1)

A developer writes "place order", which uses commands from the stock and order modules. They succeed or
fail as one.

**Why this priority**: checkout depends on it, and it is a main reason to use one database.

**Independent Test**: join commands from two sample modules, make the second fail, and check both.

**Acceptance Scenarios**:

1. **Given** a command that uses commands from modules A and B, **When** B fails, **Then** A's changes are not saved.
2. **Given** the same command, **When** all parts succeed, **Then** the changes in A and B become visible together.

---

### User Story 3 - Handle two changes at once (Priority: P2)

Two people edit the same record. The platform never silently loses one person's edit.

**Why this priority**: it matters as soon as a shop has more than one member of staff or an agent.

**Independent Test**: run two edits of the same record together, many times, and count the results.

**Acceptance Scenarios**:

1. **Given** two people opened version 5 of a record, **When** both save, **Then** one succeeds and the other is told that the record has changed.
2. **Given** a temporary database conflict, **When** a command is stopped by it, **Then** the platform tries again a limited number of times before it reports an error.

### Edge Cases

- A command takes too long: it is stopped at its time limit, and nothing is saved.
- The caller disconnects during a command: it is saved fully or not at all.
- The connection fails while saving, so the result is unknown: the caller is told that it is unknown, not that it failed. Spec F5 makes a retry safe.
- A command is tried again after a conflict: it starts from fresh data, not from values read earlier.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Every change to shop data MUST be made by a named command.
- **FR-002**: A command MUST check its input before making a change, and MUST report every invalid field.
- **FR-003**: All changes in a command MUST be saved together or not at all.
- **FR-004**: A command MUST be able to use commands from other modules as part of the same change.
- **FR-005**: A command MUST NOT contact an outside service while its changes are unsaved.
- **FR-006**: An edit MUST be refused if the record has changed since the caller read it.
- **FR-007**: The platform MUST retry temporary conflicts, up to a set limit, and MUST retry the whole outer command.
- **FR-008**: Every command MUST have a time limit.
- **FR-009**: Errors MUST be one of these kinds: invalid input, not allowed, not found, conflict, temporary, unknown result, internal. Spec F5 adds two: key reused, already done.
- **FR-010**: The platform MUST record each command's name, duration and result, without personal data.

### Key Entities

- **Command**: a named change with defined input, result and errors.
- **Caller**: who asked for the change. Spec F6 defines identity and permissions.
- **Record version**: a value that changes with every edit, used to find conflicts.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: In 1,000 runs with a failure or kill at a random point, no half-saved change is found.
- **SC-002**: In 1,000 pairs of simultaneous edits of the same version, exactly one edit in each pair succeeds.
- **SC-003**: A developer can write and test a simple command in under 30 minutes by following the guide.
- **SC-004**: Every failed command returns one of the defined error kinds.

## Assumptions

- All modules share one database. Changes across several databases are out of scope.
- Reading data does not need a command.
- The change log (F4), safe retries (F5), permissions (F6), audit (F7) and dry run (F10) add to commands later. This spec leaves a place for them but does not build them.
