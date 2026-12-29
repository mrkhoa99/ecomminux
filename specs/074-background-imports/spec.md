# Feature Specification: Imports in the background

**Feature Branch**: `074-background-imports`

**Created**: 2026-12-29

**Status**: Written without separate approval. The maintainer asked for this work

**Map code**: C15. **Needs**: C7 (bulk changes), F6 (files), F14 (scheduled jobs)

**Input**: User description: "imports in the background": staff upload a file or give its address, a worker loads it, and staff see the progress and the refused lines. A daily schedule can start it.

Until now, a program sends a file and must stay connected until the last line is done. This spec keeps that way, and adds one that needs no connection.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Load a large file and leave (Priority: P1)

A staff member uploads a file with 200,000 products, starts the import and closes the laptop. A worker does the rest. Later they see how many products were added, changed or refused.

**Why this priority**: it is what the spec is for. A lost connection must not stop a large load.

**Independent Test**: start an import, stop the worker with force in the middle, start another one, and compare the products with the file.

**Acceptance Scenarios**:

1. **Given** a file that was uploaded, **When** staff start an import, **Then** they get an answer at once, and a worker loads the file.
2. **Given** an import that runs, **When** staff look at it, **Then** they see how many lines are done, and how many were added, changed, unchanged or refused.
3. **Given** a worker that is killed in the middle, **When** another one continues, **Then** each line of the file counts exactly once in the result.
4. **Given** an import that runs, **When** staff cancel it, **Then** it stops soon, and the lines that are done stay.

---

### User Story 2 - Correct what was refused (Priority: P1)

12 of the 200,000 lines have a mistake. Staff see the number of each line, its key and what is wrong. They correct the file and import it again, and only these lines change something.

**Why this priority**: without the reasons, a result with refused lines is useless.

**Independent Test**: import a file with every kind of mistake, and compare the list with the answer of the load that exists today.

**Acceptance Scenarios**:

1. **Given** a file with wrong lines, **When** the import has ended, **Then** the list has each of them with the same code and problems as a load over a connection.
2. **Given** a file in which every line is wrong, **When** it is imported, **Then** it stops after 10,000 refused lines and says so.
3. **Given** the corrected file, **When** it is imported again, **Then** the lines that are the same are `unchanged`.

---

### User Story 3 - Fetch a file every night (Priority: P2)

The warehouse program puts a file with the stock at an address each evening. Staff save the address once. The shop fetches and loads the file every night.

**Why this priority**: many programs can write a file, but cannot call an API.

**Independent Test**: save an address, let the schedule run, and change the file in between.

**Acceptance Scenarios**:

1. **Given** a saved import for every night, **When** the time of the schedule comes, **Then** its file is fetched and loaded once.
2. **Given** a server that does not answer, **When** the night comes, **Then** the import is tried again, and in the end it has failed with the reason. The other imports still run.
3. **Given** an address inside the network of the shop, **When** it is used, **Then** it is refused, unless the operator has allowed the machine.

### Edge Cases

- The person who started the import loses the permission: the import stops and says so.
- The same key is twice in a file, and the worker was replaced in between: the second line is still refused.
- Two imports of the same kind are started: they run one after the other, in the order of their start.
- The database is away for a while: the import continues later, and nothing is refused for this reason.
- A saved import of a module that is no longer in the project: it fails with this reason.
- The night comes, and the import of the last night still runs: no second one is added.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Staff MUST be able to import a file in the background for everything that can be loaded from a file today: products, base prices and stock. A new load of a module MUST need no extra work for this.
- **FR-002**: The file MUST come from an upload or from a web address. It can have up to 1 GB, in the format of the loads that exist.
- **FR-003**: Each line MUST have the same effect, checks, code and problems as in a load over a connection.
- **FR-004**: An import MUST continue after a crash or a new version of the program. Each line MUST count exactly once in the result, and a key that repeats MUST be noticed in the whole file.
- **FR-005**: Staff MUST see the state, the times, how much of the file is done, the totals, and who started it. They MUST be able to cancel it.
- **FR-006**: Each refused line MUST be kept with its number, key, code and problems. After 10,000 refused lines, the import MUST stop.
- **FR-007**: An import MUST run with the permissions of the staff member, app or agent who started or saved it, as they are at that moment. If an access key is cancelled, its imports MUST stop.
- **FR-008**: Imports of the same kind MUST run one after the other, and MUST NOT take the workers away from other jobs.
- **FR-009**: Staff MUST be able to save an import with a name and an address, start it by hand, and choose that it runs every night. A saved address MUST be encrypted and never shown in full, because it can have a password in it.
- **FR-010**: Imports with their refused lines MUST be removed after 30 days, and an uploaded or fetched file one day after its import has ended.

### Key Entities

- **Import**: one file that is loaded once, with its state and totals.
- **Refused line**: a line of an import, and why it was refused.
- **Saved import**: a name, what is loaded, the address of the file, and whether it runs every night.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: In 20 imports whose worker is killed at a random moment, the products and the totals are the same as without a crash.
- **SC-002**: An import needs at most 20% more time than the same file over a connection.
- **SC-003**: During an import of 1 GB, the worker needs less than 200 MB more memory.
- **SC-004**: Other jobs begin within 5 seconds while three imports run.

## Assumptions

- The format stays one JSON object per line. Spreadsheets and CSV need a mapping of their columns, which is a spec of its own.
- An import never removes a product that is missing in the file. A cut-off file would otherwise empty the shop.
- All saved imports of the night begin at one time, which staff can move in the module `schedule`.
- There is no screen yet. Staff use the API until the admin exists.
