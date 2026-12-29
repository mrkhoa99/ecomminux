# Feature Specification: Audit as a module

**Feature Branch**: `068-audit-module`

**Created**: 2026-12-29

**Status**: Written without separate approval. The maintainer agreed to the rule and asked for this spec

**Map code**: F25. **Needs**: F7 (audit record), F23 (no audit entries of shoppers)

**Input**: User description: "We should avoid the framework to work directly with databases." The maintainer agreed to this rule: the framework uses the database only for tools that every
module needs, and features that people manage belong to modules. The audit record is the first one to move.

## User Scenarios & Testing *(mandatory)*

The audit record shows who did what. Today it is a part of the framework, with its tables, search and pages. It becomes the module `audit`. The framework only says "this command has ended",
and the module writes the entry.

### User Story 1 - Nothing is lost by the move (Priority: P1)

An owner has a shop with an audit record. After the update, all old entries are there, and new ones come as before.

**Why this priority**: a record with a hole proves nothing.

**Independent Test**: fill a database with the version before, update it, and compare every entry. Then kill the program many times while commands run, and compare entries and changes.

**Acceptance Scenarios**:

1. **Given** a database with entries, **When** the new version starts, **Then** every entry and every changed record is there, with the same ID.
2. **Given** a command of a staff member, app, agent or the system, **When** it is saved, **Then** its entry is saved in the same transaction, and if the entry cannot be saved, the change is not saved either.
3. **Given** a command that fails, **When** it is not one of a shopper, **Then** it has an entry with the kind of error.
4. **Given** a role that could read the audit record, **When** the new version starts, **Then** it still can.

---

### User Story 2 - Look something up as before (Priority: P1)

An operator types `ecomminux audit --staff 3`, and an app asks over HTTP. Both get what they got before.

**Why this priority**: a record that nobody can read helps nobody.

**Independent Test**: the tests of F7 and F9 for searching, with the new addresses.

**Acceptance Scenarios**:

1. **Given** entries, **When** an operator uses the command `audit` with any filter, **Then** the output is the same as before.
2. **Given** an app with the permission `audit.view`, **When** it asks for entries, **Then** it finds them with the same filters and pages as before.

---

### User Story 3 - The framework does not know who records (Priority: P2)

A developer writes their own module that sends the record to another system, and uses it instead of `audit`.

**Why this priority**: it shows that the contract is enough. Few projects need it.

**Independent Test**: a project with a recorder of its own, one with two, and one with none.

**Acceptance Scenarios**:

1. **Given** a project with another module that records, **When** commands run, **Then** this module hears of each of them.
2. **Given** two modules that record, **When** the program starts, **Then** it stops with a message that names both.
3. **Given** a project without one, **When** the program starts, **Then** it runs, and the log warns that nothing is recorded.

### Edge Cases

- The answer of the database to a commit is lost: there is one entry, whether the change was saved or not.
- A dry run: only a refused permission has an entry, as before.
- A command changes 100,000 records: the entry has all of them.
- A copy of the old version still runs during the update: its commands fail, because its table is gone. So all copies must be stopped first.
- A project leaves out the module after it was used: its tables stay, and nothing is removed.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The framework MUST NOT read or write a table of the audit record.
- **FR-002**: The framework MUST tell the recorder of each command that ends: its name, its caller, the staff member it was for, the result, the missing permission and the changed records.
- **FR-003**: For a saved command, this MUST happen in its transaction. If it fails, nothing MUST be saved.
- **FR-004**: The module MUST write the same entries as before, and none for shoppers.
- **FR-005**: The update MUST keep all entries with their IDs, and the right of each role to read them.
- **FR-006**: Searching over HTTP and on the command line MUST have the same filters and results as before.
- **FR-007**: A module MUST be able to bring commands for operators, because the framework cannot know `audit` any more.
- **FR-008**: Two recorders MUST stop the start. None MUST be allowed, with a warning in the log.
- **FR-009**: The names of callers MUST come from a function of the framework, and not from its tables.
- **FR-010**: The module MUST be able to remove entries that are too old, as before. When this runs is a part of F14.

### Key Entities

- **Recorder**: the module that hears how each command ended. A project has one at most.
- **Entry** and its **changed records**: as in F7.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: After many kills of the program, every saved change of the test has exactly one entry, and every entry has its change.
- **SC-002**: No file of the framework names a table of the audit record, except the storage change that once made it.
- **SC-003**: A command of a shopper needs no more trips to the database than before. One of all others needs one more.

## Assumptions

- **The addresses change**: `/v1/kernel/audit` becomes `/v1/audit/entries`, and the permission `kernel.read_audit` becomes `audit.view`. No admin uses them yet, so there is no time with both.
- The update needs a moment without the shop, see the edge cases.
- Backup files of old entries come with F14, which uses this module.
- Staff, apps, roles and keys are still in the framework. They move with F26.
