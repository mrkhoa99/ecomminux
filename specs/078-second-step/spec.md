# Feature Specification: Second step at staff sign-in

**Feature Branch**: `078-second-step`

**Created**: 2026-12-29

**Status**: Done. Written without separate approval. The maintainer asked for this work

**Map code**: F30. **Needs**: F19 (staff sign-in), F13 (settings)

**Input**: User description: "'staff also enter a code from their phone' -> it should be a configuration. The staff sign-in feature should be flexible enough for developer to add custom security feature."

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Protect my own account (Priority: P1)

Anna scans a picture with an app on her phone, such as Google Authenticator or 1Password. From then on, signing in needs her password and the 6 digits that the app shows.

**Why this priority**: one stolen password is enough today.

**Independent Test**: set up a phone, sign out, and sign in with the password and a code.

**Acceptance Scenarios**:

1. **Given** Anna has a phone, **When** she enters the right password, **Then** she has no sign-in until she has entered a right code.
2. **Given** a code that was used already, **When** somebody enters it again, **Then** it is refused, also within the same 30 seconds.
3. **Given** Anna is signed in, **When** she wants another phone or none, **Then** she needs a code of the old one. Somebody who finds her laptop open cannot change it.

---

### User Story 2 - The owner decides who needs it (Priority: P1)

The owner chooses in the settings: off, free to choose, needed for some roles, or needed for everybody.

**Why this priority**: the maintainer asked for a setting, and each shop is different.

**Independent Test**: try each value with staff with and without a phone.

**Acceptance Scenarios**:

1. **Given** it is needed for Anna and she has no phone yet, **When** she signs in, **Then** she sets it up at once, before she gets a sign-in.
2. **Given** somebody who may change settings, but not this one, **When** they switch it off, **Then** it is refused.

---

### User Story 3 - The phone is lost (Priority: P1)

Anna has lost her phone. She uses one of the 10 spare codes that she got at the beginning. Without them, a colleague who may manage her account removes the phone, or the operator does it at the command line.

**Why this priority**: otherwise one lost phone locks the only owner out for good.

**Independent Test**: sign in with a spare code, and once after a colleague and once after the operator has removed the phone.

**Acceptance Scenarios**:

1. **Given** a spare code was used, **When** somebody enters it again, **Then** it is refused.
2. **Given** a manager who may do less than Anna, **When** they remove her phone, **Then** it is refused.

### Edge Cases

- **The clock of the phone is a little wrong**: the code before and the one after count too.
- **The same code twice at the same moment**: one of them gets in.
- **Somebody guesses**: wrong codes count together with wrong passwords, 10 in 15 minutes, as F19 has decided.
- **The setting changes while people work**: it counts from their next sign-in.
- **A picture was made, but no code entered**: the old phone still counts, or none.
- **The key for encryption is missing or wrong**: nobody who needs the step gets in until the operator has repaired it. Phones whose key is gone can be removed at the command line.
- **The module is removed**: signing in needs only the password again.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: A signed-in staff member MUST be able to set up a phone with any app for time-based codes (RFC 6238). It MUST count only after a right code from it.
- **FR-002**: With a phone, a sign-in MUST need a code after the password, also after a new password. Each code MUST work only once.
- **FR-003**: A setting MUST say whether the step is off, free to choose, needed for the roles in a list, or needed for everybody. Without a choice, it is free to choose.
- **FR-004**: Whoever needs the step and has no phone MUST be able to set it up during the sign-in, and MUST NOT get in without it.
- **FR-005**: A setup MUST give 10 spare codes. Each MUST work once instead of a code. A new setup MUST end the old ones.
- **FR-006**: Changing or removing the own phone MUST need a code of it, or a spare code.
- **FR-007**: A manager MUST be able to remove the phone of a staff member only if they have every permission of that person, and only an owner for an owner. An operator MUST be able to remove any phone at the command line.
- **FR-008**: Changing the setting MUST need its own permission, besides the one for settings.
- **FR-009**: The secret of a phone MUST be encrypted in the database, and spare codes MUST NOT be readable there. None of them may be in the log or the audit record. Setting up, removing and using a spare code MUST be in the audit record.
- **FR-010**: It MUST be a module of its own, and use only what every developer can use.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: With each of the 4 values, staff with and without a phone get exactly what the setting says.
- **SC-002**: Of 10 requests with the same code at the same moment, exactly one gets in.
- **SC-003**: After all kinds of requests, no secret of a phone and no spare code is found in any table or in the log.
- **SC-004**: The codes are the same as the examples in RFC 6238.
- **SC-005**: Without the module, all tests of the sign-in pass unchanged.

## Assumptions

- There is no website for staff yet. The answer has the text for the picture (QR code), and the website draws it.
- Somebody who has the password of a person without a phone could set up their own phone. So staff should set it up soon after the invitation. The guide says so.
- Codes by SMS are left out. They cost money, and thieves can take over a phone number.
- Hardware keys and passkeys are left out. They need a website first, and can be another module with the same places.
- Apps and agents have keys and no second step.
