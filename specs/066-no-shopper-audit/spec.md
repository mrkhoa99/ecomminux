# Feature Specification: No audit entries of shoppers

**Feature Branch**: `066-no-shopper-audit`

**Created**: 2026-12-29

**Status**: The maintainer agreed to the decision. The spec was written without separate approval

**Map code**: F23. **Needs**: F7 (audit record). **Changes**: FR-001 and FR-005 of [spec 007](../007-audit-record/spec.md)

**Input**: User description: "We save the requests to database. Our database will grow fast and heavy." And then: "start with stop auditing shoppers"

## User Scenarios & Testing *(mandatory)*

### User Story 1 - The record is about the people who run the shop (Priority: P1)

A shop has 100,000 changes a day. Nearly all are shoppers who fill a cart. The owner opens the audit record, and sees what staff, apps and agents have done. The database does not grow
by what nobody asks for.

**Why this priority**: it is what the spec is for. Entries of shoppers would need about 20 GB a year in such a shop.

**Independent Test**: let every kind of caller do the same, and count the entries.

**Acceptance Scenarios**:

1. **Given** a visitor or a signed-in customer, **When** their command is saved, refused, fails or is repeated, **Then** the audit record has no entry.
2. **Given** a staff member, an app, an agent or the system, **When** they do the same, **Then** there is an entry as before.
3. **Given** a shopper who changes something, **When** it is saved, **Then** indexes and other modules hear of it as before.

### Edge Cases

- A staff member changes something for a customer, such as an address: this is a command of the staff member, so it has an entry.
- A job works after a shopper has ordered: this is the system, so it has an entry.
- A shopper tries what only staff may do: this is refused, and only in the log of the program, as before.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Commands of visitors and customers MUST NOT have an entry in the audit record, whatever the result.
- **FR-002**: Commands of all other callers MUST have the same entries as before.
- **FR-003**: The change log MUST have the changes of everybody.
- **FR-004**: Every command MUST be in the log of the program, with its caller and result.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: For each kind of caller with each kind of result, the number of entries is right.

## Assumptions

- **What a shopper has done is in the data itself**: the order, its payments and the addresses.
- **Nobody can look up later who changed a cart.** The log of the program has the commands, for as long as the operator keeps it.
- Entries that exist already stay until they are too old.
- A shop that must keep them can get a setting for it later.
- **Changed by [spec 068](../068-audit-module/spec.md)**: the module `audit` decides this now. The framework tells it of every caller.
