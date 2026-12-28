# Feature Specification: Customer accounts

**Feature Branch**: `056-customer-accounts`

**Created**: 2026-12-28

**Status**: Written without separate approval. The maintainer asked for this

**Map code**: U1. **Needs**: F9 (HTTP API rules). It also uses F6 (identity), F8 (background worker), F12 (replaceable services) and C4 (channels)

**Input**: User description: "A shopper can register, sign in and reset a password."

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Register (Priority: P1)

A shopper enters a name, an email address and a password, and has an account. From now on the shop knows who they are, on this device and on others.

**Why this priority**: groups, addresses, and carts that move from the phone to the laptop all need an account.

**Independent Test**: register, then use a cart as this customer.

**Acceptance Scenarios**:

1. **Given** an email address without an account, **When** a shopper registers, **Then** they have an account and are signed in.
2. **Given** an address that has an account, also with other capital letters, **When** somebody registers with it, **Then** this is refused, and the account stays as it was.
3. **Given** 20 requests for one address at the same moment, **When** all are done, **Then** there is one account.
4. **Given** a customer who is signed in on two devices, **When** they use a cart on both, **Then** it is the same cart. Nobody else sees it.

---

### User Story 2 - Sign in and sign out (Priority: P1)

A customer comes back, signs in with the email address and the password, and signs out on a computer that is not theirs.

**Why this priority**: without it, an account is of no use after the first visit.

**Independent Test**: sign in with right and wrong passwords, also many at once, and sign out.

**Acceptance Scenarios**:

1. **Given** an account, **When** its owner signs in with the right password, **Then** they are signed in, and other devices stay signed in.
2. **Given** a wrong password, or an address without an account, **When** somebody signs in, **Then** both get the same answer.
3. **Given** many wrong passwords at the same moment, **When** they are tried on one account, **Then** at most 10 count, and after that even the right one is refused for 15 minutes.
4. **Given** a customer who signs out, **When** the old sign-in is used again, **Then** it is refused. Their other devices stay signed in.

---

### User Story 3 - Reset a password (Priority: P2)

A customer has forgotten the password. They ask for a message, open its link, and choose a new one.

**Why this priority**: it happens every day in a shop, but the first two stories can be shown without it.

**Independent Test**: a sample module that collects the messages. Ask, use the code, and use it again.

**Acceptance Scenarios**:

1. **Given** an account, **When** its owner asks for a reset and uses the code from the message, **Then** the new password works, the old one does not, and all devices are signed out except this one.
2. **Given** an address without an account, **When** somebody asks for a reset, **Then** the answer is the same, and no message is sent.
3. **Given** a code that was used, is older than an hour, or was never given, **When** somebody uses it, **Then** the answer is the same for all three, and nothing changes.
4. **Given** a mail server that does not answer, **When** a customer asks, **Then** the shop tries again later.

### Edge Cases

- Somebody signs in with the old password at the moment when it is reset: the old password never gives a sign-in that stays.
- An account is blocked after wrong passwords: a reset opens it again at once.
- Somebody asks for hundreds of resets for one address: at most 3 messages in an hour.
- Two requests use one code at the same moment: one of them wins.
- A shop without a module that sends messages: customers can register and sign in. A reset sends nothing, and the operator sees this in the log and the list of jobs.
- A customer calls an endpoint of staff: refused, because a customer never has a permission.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: A shopper MUST be able to register with a name, an email address and a password. One address MUST have at most one account.
- **FR-002**: A password MUST have 8 to 200 characters. It MUST be saved only in a form that makes guessing slow and costly.
- **FR-003**: A customer MUST be able to sign in on several devices, and to sign out on one of them. A sign-in MUST end after 90 days.
- **FR-004**: Every request of a customer MUST count as this customer in all modules and in the audit record. A customer MUST NOT have any permission.
- **FR-005**: A wrong password and an address without an account MUST get the same answer after the same time. Only the block of FR-006 may show a difference.
- **FR-006**: After 10 wrong passwords in a row, an account MUST refuse every sign-in for 15 minutes.
- **FR-007**: A customer MUST be able to get a code to choose a new password. It MUST work once and for an hour. The answer MUST NOT say whether there is an account.
- **FR-008**: A new password MUST end all earlier sign-ins and codes of the account, on every running copy of the platform.
- **FR-009**: The way to send messages MUST be replaceable by a module. No request may wait for it, and a failure MUST be tried again.
- **FR-010**: Passwords, sign-ins and codes MUST NOT be in the database, the log or the audit record. Email addresses and names MUST NOT be in the log.

### Key Entities

- **Account**: a customer with a name, an email address and a password.
- **Session**: a sign-in on one device. It ends by time, by signing out, or by a new password.
- **Reset**: a request for a new password, with a code that works once.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: Of 20 registrations of one address at once, exactly one succeeds.
- **SC-002**: Of 100 wrong passwords at once, at most 10 are counted before the account is blocked.
- **SC-003**: While old passwords are used and reset at the same time, no sign-in with an old password works after the reset.
- **SC-004**: After all kinds of requests, no secret is found in any table or in the log.
- **SC-005**: Recognising a customer adds less than 1 millisecond to a request.

## Assumptions

- **Registering says when an address is taken.** Hiding it needs a message for each registration, and a shop without a mail module could then have no customers. So somebody can find out whether an address has an account. Request limits (F20) make this slow for many addresses.
- **An address is not proven when somebody registers.** Other modules must not show old orders only because an address is the same.
- **There is no module for a real mail server yet**, as there is none for a real bank. It gets its own row in the map (F22).
- The cart and the orders of a guest stay with the guest. A2 joins the carts. Orders of a guest can still be read with the header `Visitor`.
- Changing the name, the address or the password in the account, deleting an account, and lists for staff come later, with U2 and U3.
- Staff sign in with F19. It can use the same sessions.
- One account is for all markets and channels of a shop.
