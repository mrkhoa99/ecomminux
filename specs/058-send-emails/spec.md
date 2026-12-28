# Feature Specification: Send emails

**Feature Branch**: `058-send-emails`

**Created**: 2026-12-28

**Status**: Written without separate approval. The maintainer asked for this

**Map code**: F22. **Needs**: F8 (services), F12 (jobs), F13 (settings)

**Input**: User description: "Messages of the shop reach a customer through the mail server of the merchant." The maintainer added: the configuration is a setting.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A customer gets the link for a new password (Priority: P1)

A customer has forgotten the password and asks for a new one. An email with a link arrives.

**Why this priority**: without it, a customer who forgets the password has lost the account.

**Independent Test**: a small mail server in the test. Ask for a new password, read the email, and use the code in it.

**Acceptance Scenarios**:

1. **Given** a shop with a mail server, **When** a customer asks for a new password, **Then** an email with a link arrives, and the code in it works.
2. **Given** a server that does not answer, **When** the job runs, **Then** it tries again later, and the email arrives when the server is back.
3. **Given** a server that refuses this address for good, **When** the job runs, **Then** it stops, and the log says why without the address.
4. **Given** a shop whose settings are not complete, **When** the job runs, **Then** the error names the setting that is missing.

---

### User Story 2 - Staff set up the emails (Priority: P1)

Staff choose the server, the sender, the link and the text, also for one market or channel. They send a trial email to see whether it works.

**Why this priority**: every merchant has another mail server.

**Independent Test**: change each setting, and look at the next email.

**Acceptance Scenarios**:

1. **Given** another text for a French channel, **When** a customer asks there, **Then** the email has this text. Other channels keep theirs.
2. **Given** a text without the link, or a link without its code, **When** staff save it, **Then** it is refused.
3. **Given** complete settings, **When** staff ask for a trial, **Then** an email goes to the address of the sender.

### Edge Cases

- The server offers no encryption: nothing is sent, unless staff have chosen a connection without encryption.
- A name or a subject with a line break cannot add a header to the email.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The platform MUST send the messages for customers as emails, through the mail server in the settings.
- **FR-002**: The server, port, user and encryption MUST be settings of the shop. The password MUST be a secret.
- **FR-003**: The sender, the link, the subject and the text MUST be settings, also for a market or a channel.
- **FR-004**: The link MUST use HTTPS, except on the own computer, and have one place for the code. The text MUST have a place for the link.
- **FR-005**: The connection MUST be encrypted, and the certificate checked, unless staff choose otherwise.
- **FR-006**: A failure that can pass MUST be tried again. One that cannot MUST stop.
- **FR-007**: The log MUST NOT have an address, a name, a code or the password.
- **FR-008**: Staff with a permission MUST be able to send a trial email, only to the address of the sender.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A customer can choose a new password with only the email.
- **SC-002**: After all tests, no address, code or password is in the log.
- **SC-003**: A server that never answers holds a job for at most 60 seconds.

## Assumptions

- Emails are plain text. HTML can come later.
- The email does not have the name of the customer. Strangers can register with any address and any name, and the shop would send their words.
- Whoever can change the link could collect codes and take accounts. So `kernel.edit_settings` is for few people, and the guide says so.
