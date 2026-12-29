# Feature Specification: Audit Record

**Feature Branch**: `007-audit-record`

**Created**: 2026-12-25

**Status**: Approved

**Map code**: F7. **Needs**: F6 (identity and permissions), and through it F3, F4 and F5

**Input**: User description: "Every command shows who ran it, for whom, and the result."

## User Scenarios & Testing *(mandatory)*

Today, the platform knows who runs a command, but forgets it when the command ends. With this spec, each command leaves
an **entry** in the **audit record**: who ran it, for whom, when, what it changed, and the result. A shop owner can then
answer "who changed this price?" and "what did this agent do last night?".

The users of this spec are shop owners, who ask these questions, and operators, who look into a problem.

### User Story 1 - See who did what (Priority: P1)

A product has a wrong name. The shop owner looks up the product and sees that the agent "Text helper" changed it on
Tuesday at 14:05, working for Anna.

**Why this priority**: this is the reason for the record. Without it, nobody can safely let an agent change a real shop.

**Independent Test**: run commands as every kind of caller, and compare the entries with what was done.

**Acceptance Scenarios**:

1. **Given** a staff member or an app, **When** its command is saved, **Then** one entry shows the caller, the command, the time, the changed records and the result.
2. **Given** an agent, **When** its command is saved, **Then** the entry also shows the staff member it worked for at that moment.
3. **Given** a platform that is killed at any point, **When** it starts again, **Then** every saved change has its entry, and no entry shows a change that was not saved.
4. **Given** a command that uses other commands, **When** it is saved, **Then** there is one entry, for the outer command, with all the changed records.

---

### User Story 2 - See what was refused or failed (Priority: P1)

An agent tries to refund an order 40 times, although it may not. The shop owner sees this and switches it off.

**Why this priority**: refused attempts are often the first sign of a stolen key or an agent that was tricked.

**Independent Test**: run commands that are refused, fail or are sent twice, and read the entries.

**Acceptance Scenarios**:

1. **Given** a caller without the needed permission, **When** they run a command, **Then** an entry shows the attempt, that it was refused, and which permission was missing.
2. **Given** a staff member, app or agent whose command fails for another reason, **When** it ends, **Then** an entry shows the kind of error and no changed records.
3. **Given** a request that is sent again with the same retry key, **When** it gets the first answer, **Then** its entry says that it was a repeat, so that the change is not counted twice.

---

### User Story 3 - Search and trust the record (Priority: P2)

A shop owner looks for everything that Anna and her agents did last week. Nobody can remove their own traces.

**Why this priority**: the entries are useful only if they can be found and believed. The first two stories can be shown by reading the entries directly.

**Independent Test**: fill the record with many entries, search it as different callers, and try to change it.

**Acceptance Scenarios**:

1. **Given** many entries, **When** a caller with the permission to read the record searches by caller, staff member, command, changed record, result or time, **Then** they get the matching entries, newest first, one page at a time.
2. **Given** a caller without that permission, **When** they read the record, **Then** it is refused.
3. **Given** any caller, including an owner, **When** they look for a way to change or remove a chosen entry, **Then** the platform has none.
4. **Given** entries older than the keeping time, **When** the platform cleans up, **Then** only those are removed, and the clean-up has its own entry.

### Edge Cases

- A person, app or agent was switched off later: old entries still show who it was.
- The database cannot be reached, so a failed command cannot get an entry: the caller gets the normal error, and the attempt is written to the program's log.
- The entry of a successful command cannot be saved: the command is not saved either.
- The connection is lost while saving, so the caller does not know the result: if the change was saved, its entry is there. If it was not, the record never says that it was.
- The caller disconnects while the command is still running: there is no result to record, so the attempt is only written to the program's log, with the caller. If the change was being saved at that moment, its entry is saved with it.
- A command is tried again by the platform after a conflict: there is one entry, not one for each attempt.
- A command succeeds but changes nothing: it has an entry without changed records.
- A visitor's command fails, or a key is unknown, expired or cancelled: this is only written to the program's log. Otherwise anyone on the internet could fill the shop's storage. If the platform already knew the caller, and the key is cancelled just before the command runs, there is an entry.
- An entry's changed record was deleted, or its module was removed: the entry stays as it was.
- One command changes many thousands of records: its entry must still show all of them, and searching must not become slow.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Every command that is saved MUST have exactly one entry, saved together with its changes or not at all.
- **FR-002**: An entry MUST show the caller, the command, the time it ended, the result, and each changed record with what happened to it.
- **FR-003**: An entry of an agent MUST also show the staff member it worked for at that moment.
- **FR-004**: Every command of a staff member, app, agent or the system that is refused or fails MUST have an entry with the kind of error, and the missing permission if there is one. If this entry cannot be saved, the attempt MUST be in the program's log.
- **FR-005**: An answer that is given again because of a retry key MUST have its own entry, marked as a repeat.
- **FR-006**: An entry MUST NOT contain the command's input or output, an access key, or a customer's personal data.
- **FR-007**: Developers MUST NOT have to do anything for a command to be recorded, and MUST NOT be able to switch it off for one command.
- **FR-008**: Callers with a permission for it MUST be able to search the record by caller, staff member including their agents, command, changed record, result and time, in pages, newest first. An operator MUST be able to do the same from the command line.
- **FR-009**: The platform MUST NOT offer a way to change an entry, or to remove one before its time.
- **FR-010**: Entries MUST be kept for 1 year unless the shop chooses another time. Removing older ones MUST NOT block commands.

### Key Entities

- **Entry**: what one command did: who, for whom, which command, when, and the result. It never changes.
- **Changed record**: a kind of record, its ID and what happened, such as "product 12, renamed". An entry has none, one or many.
- **Result**: saved, repeated, or the kind of error, such as refused.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: In a test of 1,000 commands sent at the same time to two running copies, with some refused, failed or repeated and some copies killed, the saved changes and the entries for them match exactly.
- **SC-002**: In a test of every kind of caller with every kind of result, each entry shows the right caller, staff member, result and changed records.
- **SC-003**: With 1 million entries, each kind of search gives its first page in less than 1 second.
- **SC-004**: The entry adds less than 1 millisecond to a typical command that changes one record.
- **SC-005**: Secret test texts that are sent as input cannot be found in the record after the tests.

## Assumptions

- **The input is not saved.** The record says that Anna changed the price of product 12, not that it went from 10 to 12 EUR. Inputs contain names, addresses and sometimes secrets, and a record that nobody can change is the wrong place for them. A module that needs old values keeps its own history.
- The changed records are the ones that commands already report to the change log (F4). The record keeps its own copy, because the change log is emptied after 7 days.
- Reading data is not recorded, only commands.
- Somebody with direct access to the database can change the record. Protection against that, such as a copy in another place, is not included.
- What the operator does from the command line is shown as the system, with the name of the task. The platform does not know which person used the server.
- The endpoints for the admin come with F9, and the page in the admin comes later. Until F13, the keeping time is chosen in code, and until F14, an operator or the project's code starts the clean-up.
- Who approved an agent's action is added by the later agent specs.
- A restored backup has the record as it was at that time.
- **Changed by [spec 066](../066-no-shopper-audit/spec.md)**: visitors and customers have no entries, also if their command is saved or repeated.
- **Changed by [spec 068](../068-audit-module/spec.md)**: the record is the module `audit`, with other tables, addresses and another permission. The entries are the same.
- The design is our own. Contributors do not look at Medusa's proprietary `audit` module (constitution, principle VIII).
