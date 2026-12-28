# Feature Specification: Dry run

**Feature Branch**: `065-dry-run`

**Created**: 2026-12-28

**Status**: Written without separate approval. The maintainer asked for this

**Map code**: F10. **Needs**: F4 (change log), F9 (HTTP API rules)

**Input**: User description: "A command reports its exact changes without saving them."

## User Scenarios & Testing *(mandatory)*

### User Story 1 - See what would happen (Priority: P1)

An agent wants to delete a customer group. Before it does so, it asks the shop what would happen, and shows this to a staff member. The staff member says yes, and the
agent sends the same request again, now for real.

**Why this priority**: it is what the spec is for. People can only approve what they can see.

**Independent Test**: send a change as a dry run, compare every table of the database, and send it for real.

**Acceptance Scenarios**:

1. **Given** a change that is allowed, **When** a client sends it as a dry run, **Then** the answer has what the change would answer, and each record that it would change.
2. **Given** a dry run, **When** it has ended, **Then** nothing in the database is different.
3. **Given** a change that would be refused, **When** it is sent as a dry run, **Then** the error is the same.
4. **Given** a dry run with a retry key, **When** the same request is sent for real with this key, **Then** it is done.

---

### User Story 2 - Never by mistake for real (Priority: P1)

A client asks for a dry run where there is none, or writes it wrongly. The shop refuses, and does nothing.

**Why this priority**: somebody who asks for a dry run and gets a real change has a real damage.

**Independent Test**: send dry runs to each kind of endpoint, and wrong values of the header.

**Acceptance Scenarios**:

1. **Given** an endpoint that cannot do it, **When** a client asks for a dry run, **Then** it is refused, and nothing happens.
2. **Given** a wrong value of the header, such as `yes`, **When** the request comes, **Then** it is refused, and nothing happens.

### Edge Cases

- A rule that the database checks only at the end is broken: the dry run finds it too.
- Something changes between the dry run and the real request: the real one checks everything again.
- A caller without the permission asks what would happen: this is refused, and is in the audit record as always.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: A client MUST be able to send a change as a dry run. The shop MUST run it with all checks and hooks, and save nothing.
- **FR-002**: The answer MUST have the output of the change, and each entry that it would write to the change log, in the same order.
- **FR-003**: A dry run MUST need the same permission, and give the same errors.
- **FR-004**: A dry run MUST NOT need a retry key, and MUST NOT use one up.
- **FR-005**: Where a dry run is not possible, or its header is wrong, the request MUST be refused before any work.
- **FR-006**: The answer MUST say that it was a dry run.
- **FR-007**: A dry run MUST NOT be in the audit record, because nothing has happened. A refused permission MUST be.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: After dry runs with every kind of result, each row of each table is as before.
- **SC-002**: For every kind of error, the dry run and the real change give the same one.

## Assumptions

- **The answer names the records, and not the old and new values.** The commands do not know the old values, and a client can read them.
- **New records get other IDs** when the change is done for real, because the database never gives an ID twice.
- **Not possible yet**: changes that ask a company or look something up first, such as placing an order, changes whose answer is a secret, files, and loading a file with many
  lines. For lines, each one would have to see those before it, so this needs its own spec.
- A dry run holds the same locks for the same short time as the change itself.
