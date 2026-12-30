# Feature Specification: Strangers cannot block an account

**Feature Branch**: `084-known-devices`

**Created**: 2026-12-30

**Status**: Built. Written without separate approval. The maintainer asked for this work

**Map code**: F34. **Needs**: F19 (staff sign-in), U1 (customer accounts), F20 (limits for requests)

**Input**: Somebody who knows the address of a customer or staff member cannot keep them from signing in with wrong passwords, and guessing stays as slow as now.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A known device signs in during an attack (Priority: P1)

A stranger enters wrong passwords for Anna all day. Anna signs in with the laptop that she used last week, and notices nothing.

**Why this priority**: 10 wrong passwords every 15 minutes were enough to keep anybody out.

**Independent Test**: block an account, and sign in with the text of a known device.

**Acceptance Scenarios**:

1. **Given** a blocked account, **When** a known device sends the right password, **Then** it is signed in, and the stranger gets no more tries by it.
2. **Given** a shop with a second step, **When** a known device answers it during the attack, **Then** it is signed in.
3. **Given** a known device, **When** it sends 10 wrong passwords or codes, **Then** only this device is blocked for 15 minutes.

---

### User Story 2 - A new device gets in with a new password (Priority: P2)

Anna has a new phone during the attack. She asks for a new password, and is signed in.

**Why this priority**: it is rare, but without it she would have to wait for the end of the attack.

**Independent Test**: block the account, choose a password with a code, block it again, and answer the second step.

**Acceptance Scenarios**:

1. **Given** a blocked account, **When** somebody chooses a new password, **Then** their device is known at once, also before a second step.
2. **Given** known devices, **When** the password changes or a staff member is switched off, **Then** all devices from before are forgotten.

### Edge Cases

- **Two people share a browser**: the text belongs to one account. For the other one it is as if there were none.
- **A website that does not send the text**: everything is as before, also the block.
- **Somebody signs in on many devices**: the last 5 are known, for a year after the last use.
- **Staff who change their phone during an attack**: they are signed in, but the change is refused while the account is blocked, as before.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Whoever signs in completely on an unknown device MUST get a secret text for this device. With it, the device is known for this account.
- **FR-002**: Wrong answers without a known device MUST count together, and 10 MUST block everybody without one for 15 minutes.
- **FR-003**: Wrong answers of a known device MUST count only for it, and 10 MUST block only it for 15 minutes.
- **FR-004**: A sign-in of a known device MUST NOT give strangers more tries.
- **FR-005**: An account MUST NOT have more than 5 known devices.
- **FR-006**: A new password MUST forget all devices, and make the one that chose it known before any other step.
- **FR-007**: Only a fingerprint of the text may be saved, and no network address.
- **FR-008**: A wrong password for an address without an account MUST take as long as for one with an account, also if the disk of the database is slow.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: No number of wrong passwords of strangers stops a known device.
- **SC-002**: Strangers have 10 tries in 15 minutes for each account, as before.
- **SC-003**: With a disk that needs 25 ms, the times of FR-008 differ by less than 2 ms.
