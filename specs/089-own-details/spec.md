# Feature Specification: Customers change their own details

**Feature Branch**: `089-own-details`

**Created**: 2026-12-30

**Status**: Built. Written without separate approval

**Map code**: U4. **Needs**: U1 (customer accounts), F22 (emails)

**Input**: A customer can change their name, password and email address. A new address counts after a link sent to it was opened.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A new email address (Priority: P1)

A customer asks for another address with the password, and confirms it with a link that was sent there.

**Independent Test**: ask, read both messages, confirm, and sign in with the new address.

**Acceptance Scenarios**:

1. **Given** a customer who is signed in, **When** they ask with the right password, **Then** the new address gets a link and the old one a warning, and the old one still counts.
2. **Given** the link, **When** the same customer opens it while signed in, **Then** the new address counts.
3. **Given** the link, **When** a guest or another customer opens it, **Then** nothing changes.
4. **Given** a thief with the password, **When** the customer reads the warning and chooses a new password, **Then** the link does not work any more.

### User Story 2 - A new password (Priority: P1)

A customer changes the password with the one until now.

**Independent Test**: sign in on two devices, and change it on one.

**Acceptance Scenarios**:

1. **Given** two devices, **When** the password is changed on one, **Then** the other is signed out, and the first one goes on with a new session.
2. **Given** a wrong password, **When** somebody tries, **Then** it counts as for signing in, and nothing changes.

### User Story 3 - A new name (Priority: P2)

**Acceptance Scenarios**:

1. **Given** a customer, **When** they send another name, **Then** the account has it, and old orders keep the old one.

### Edge Cases

- **Somebody has the new address already**: the answer is the same, and no link is sent. If they register it while the link is on its way, the confirmation is refused.
- **The mail server does not answer**: both messages are tried again. The warning goes to the old address, also if the change has happened meanwhile.
- **A code for a new password that was sent to the old address**: it does not work after the change.
- **The account is deleted**: everything about changes goes with it.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: A customer MUST be able to change the own name.
- **FR-002**: A new password and a new address MUST need the password until now. Wrong ones count as for signing in.
- **FR-003**: A new password MUST end all sessions, known devices, codes and open changes of the address, and give this device a new session.
- **FR-004**: A new address MUST count only after its code was sent back by the same customer, signed in, within an hour, once.
- **FR-005**: The old address MUST get a warning when a change is asked for. It does not have the new address.
- **FR-006**: The message to the new address MUST NOT say anything about the customer.
- **FR-007**: The answer MUST NOT say whether somebody has the new address.
- **FR-008**: One account MUST NOT ask more than 3 times in an hour, and one address MUST NOT get more than 3 links in an hour.
- **FR-009**: No address and no code may be in a job or in the log.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A stolen session alone cannot change the password or the address.
- **SC-002**: A stranger who gets the link by mistake cannot get into the account.
