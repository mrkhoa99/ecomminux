# Feature Specification: Security review

**Feature Branch**: `081-security-review`

**Created**: 2026-12-30

**Status**: Built. Written without separate approval. The maintainer asked for this work

**Map code**: F31. **Needs**: F19 (staff sign-in), F30 (second step), C18 (addresses for staff), F33 (own log files)

**Input**: Before the first real shop, the whole platform is checked for ways to get in, to get more permissions and to read private data.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Settings do not open the accounts of customers (Priority: P1)

A staff member who may change settings, such as the name of the sender, cannot send the codes for new passwords of customers to another website.

**Why this priority**: it was a way to every account of a customer, with a permission that sounds harmless.

**Independent Test**: a key with only `setting.edit` cannot change the link or the text, but can change the subject.

**Acceptance Scenarios**:

1. **Given** a key with `setting.edit`, **When** it changes `email.reset_link` or `email.reset_text`, **Then** it is refused with the name of the missing permission.
2. **Given** a key with `email.edit_reset` too, **When** it changes them, **Then** they are saved, but the mail server stays closed.

---

### User Story 2 - Nobody can try thousands of coupon codes (Priority: P1)

A stranger who tries codes is stopped by the limit of requests after a few.

**Why this priority**: specs 036 and 043 ask for it, and nobody had built it. One address could try 30,000 codes in a minute.

**Independent Test**: entering codes counts as 50 requests, like a password.

**Acceptance Scenarios**:

1. **Given** the usual limits, **When** one address sends codes again and again, **Then** it gets about 60 answers in a minute, with at most 10 codes in each.

---

### User Story 3 - Other users of the server cannot read private files (Priority: P2)

Uploads, downloads for sale, copies of logs and the log of the scheduled jobs are only for the user of the program and the group.

**Why this priority**: the log had this protection already, but its copy in the backup and the other files did not. It needs somebody who is on the server already.

**Independent Test**: a new file has no rights for others.

---

### User Story 4 - Known holes in libraries are found (Priority: P2)

Each pull request, and each day without one, asks the public list of security holes about all libraries.

**Why this priority**: the platform uses more than 300 libraries, and nobody would have noticed a hole in one.

**Independent Test**: the check passes now, and names a library with a known hole.

### Edge Cases

- **A shop where somebody without the new permission changed the two settings before**: they need it now. The guide says so. Owners have it.
- **Files from before this version** keep their rights. The guides say how to change them.
- **A shopper who enters some codes**: 10 entries at once are allowed, and then one each second.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: `email.reset_link` and `email.reset_text` MUST need the permission `email.edit_reset` besides `setting.edit`.
- **FR-002**: Entering coupon codes MUST count as 50 requests.
- **FR-003**: Every file that the platform writes to a folder MUST have no rights for other users of the server.
- **FR-004**: CI MUST fail for a library with a known security hole, and for one that does not come from crates.io.
- **FR-005**: Each finding MUST be fixed, or be on the map, or be written down with the reason why it stays.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: Each fix has a test that fails without it.
- **SC-002**: One address can try about 600 codes in a minute, instead of 30,000.
- **SC-003**: The five areas in [research.md](research.md) were read, from the request to the SQL.

## Assumptions

- Windows has no such rights for files, so FR-003 is only for Unix.
- A review finds what somebody thinks of. It does not replace a test by somebody from outside before a large shop.
