# Feature Specification: Attacks on sign-ins are seen

**Feature Branch**: `083-attacks-are-seen`

**Created**: 2026-12-30

**Status**: Built. Written without separate approval. The maintainer asked for this work

**Map code**: F36. **Needs**: F19 (staff sign-in), F20 (limits for requests), F29 (logs and error reports)

**Input**: An operator sees in the log when a staff member is blocked, or when one sender tries many accounts.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A blocked staff member is seen (Priority: P1)

Somebody guesses the password of a staff member. After the tenth wrong one, the account is blocked, and the log has one warning.

**Why this priority**: before, nothing showed it. Somebody could guess for weeks.

**Independent Test**: ten wrong passwords give one warning, and more of them give no other.

**Acceptance Scenarios**:

1. **Given** nine wrong passwords, **When** the tenth comes, **Then** the log has one warning with the ID of the staff member and of the request.
2. **Given** nine wrong codes from a phone, **When** the tenth is right, **Then** there is no warning.
3. **Given** a blocked account, **When** more passwords come, **Then** there is no other warning until it is open and blocked again.

---

### User Story 2 - One sender with many accounts is seen (Priority: P1)

Somebody has a list of stolen passwords, and tries each account once. No account is ever blocked, but the log has one warning.

**Why this priority**: this is the usual attack on shops, and blocking does not notice it.

**Independent Test**: wrong passwords for 20 accounts from one address give one warning.

**Acceptance Scenarios**:

1. **Given** wrong passwords for 19 accounts from one sender, **When** they try another one, **Then** there is one warning. It does not matter whether the accounts exist, are blocked, or belong to staff or customers.
2. **Given** the same from two senders, **When** neither has 20, **Then** there is no warning.

### Edge Cases

- **An attack from many addresses**: each has few accounts, so nothing is seen but blocked staff. The service in front of the shop must find it.
- **Several copies of the program**: each counts for itself, as the limits do.
- **A large office with one address**: 20 people who all mistype in 15 minutes give a warning. Nothing is blocked by it.
- **An attack from very many senders at once**: after 10,000, the counting begins again, so that memory stays small.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The log MUST have one warning when 10 wrong passwords or codes block a staff member, with their ID.
- **FR-002**: The log MUST have one warning when a sender enters wrong passwords for 20 accounts in 15 minutes, and at most one in that time.
- **FR-003**: Each warning MUST have the ID of the request.
- **FR-004**: No warning may have a network address, an email address, a password or a code.
- **FR-005**: The answers to whoever signs in MUST stay the same.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: An operator finds the address of the sender with the ID of the request in the log of the proxy.
- **SC-002**: An attack that goes on for hours gives at most 4 warnings an hour for a sender, and 4 for a staff member.

## Assumptions

- Blocked customers have no warning of their own. A large shop always has some who mistype.
