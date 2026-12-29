# Feature Specification: Staff sign-in, and managing staff and roles

**Feature Branch**: `077-staff-sign-in`

**Created**: 2026-12-29

**Status**: Done. Written without separate approval. The maintainer asked for this work

**Map code**: F19. **Needs**: F6 (access), F9 (API rules), F22 (emails), C18 (addresses for staff)

**Input**: User description: "how the admin to create a new staff with custom access control list? For example, the admin wants to create the marketing staff who is only able to create, edit, update and delete the promotion codes?"

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Work in the shop (Priority: P1)

Anna gets an email with a link, chooses a password and signs in. From then on, each request counts as Anna.

**Why this priority**: today a staff member cannot send a single request. Only apps and agents have keys.

**Independent Test**: add Anna, choose a password with the code, sign in, and change something. The audit record names Anna.

**Acceptance Scenarios**:

1. **Given** Anna is signed in, **When** she signs out, gets a new password or is switched off, **Then** her sign-in ends at once, on every running copy.
2. **Given** a wrong password, or an address that nobody has, **When** somebody signs in, **Then** the answer and its time are the same.
3. **Given** Anna has forgotten her password, **When** she asks for a new one, **Then** she gets an email with a link that works once and for an hour.

---

### User Story 2 - Add a colleague with few permissions (Priority: P1)

An owner makes the role "Marketing" with `promotion.view` and `promotion.edit`, and adds Anna with it.

**Why this priority**: the rules exist, but only a developer can use them.

**Independent Test**: do it over the API only. Anna can change a coupon code, and cannot change a price.

**Acceptance Scenarios**:

1. **Given** the list of all permissions with their descriptions, **When** the owner makes a role from two of them and adds Anna with it, **Then** Anna gets an email and can do only this.
2. **Given** a manager who is not an owner, **When** they give a role with a permission that they do not have, **Then** it is refused.
3. **Given** the same manager, **When** they change the email address of somebody who may do more, **Then** it is refused. Otherwise they could take over that account with a new password.

---

### User Story 3 - The first owner (Priority: P1)

A new shop has nobody who could add staff, and no settings for email. The operator adds the first owner at the command line and gets a code for the password.

**Why this priority**: without it, nobody can start.

**Independent Test**: set up an empty shop, run `add-owner`, choose a password and sign in, without any email.

**Acceptance Scenarios**:

1. **Given** the only owner has lost the password and email does not work, **When** the operator asks for a new code at the command line, **Then** the owner can sign in again.

---

### User Story 4 - A developer adds a security feature (Priority: P2)

A company wants its staff to sign in only from its own network, and to confirm with a hardware key. A developer writes a module for it, and changes nothing in the platform.

**Why this priority**: each company has its own rules, and copies of the platform with changed code cannot be updated.

**Independent Test**: a small module in the tests adds a rule and a step. Without the module, the sign-in is as before.

**Acceptance Scenarios**:

1. **Given** a module with a step for some staff, **When** one of them enters the right password, **Then** the answer names the step instead of giving a sign-in. After the right answer to it, the sign-in starts.
2. **Given** a module with a rule, **When** it refuses, **Then** nobody gets a sign-in, and the reason is in the log and in the audit record.
3. **Given** two modules with a step each, **When** somebody signs in, **Then** both steps are needed.
4. **Given** a module whose step has an error, **When** somebody signs in, **Then** they are refused. An error never lets anybody in.

### Edge Cases

- **Staff from before this version** have no email address. They keep their ID and roles, and cannot sign in until somebody adds an address.
- **The same address for a customer and a staff member**: these are two accounts. Neither sign-in works for the other.
- **An agent or app** cannot sign in, add staff or change roles.
- **Two people add the same address at once**: one of them gets an error.
- **The last active owner** cannot be switched off or lose the role, as today.
- **An invitation that was never used** ends after 3 days, and can be sent again.
- **A role changes while somebody works**: it counts from their next request, as today.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Staff MUST be able to sign in with an email address and a password, on several devices, and to sign out. A sign-in MUST end after 12 hours.
- **FR-002**: Every request of a signed-in staff member MUST count as this person, for permissions and in the audit record. Signing out, a new password and switching off MUST count at once, on every copy.
- **FR-003**: A password MUST have 12 to 200 characters. A wrong password and an unknown address MUST get the same answer after the same time. After 10 wrong ones in a row, the account MUST refuse sign-ins for 15 minutes.
- **FR-004**: Staff MUST be able to ask for a new password. The code MUST work once and for an hour, and the answer MUST NOT say whether the address is known.
- **FR-005**: A caller with `access.manage` MUST be able to list, add, change, invite, and switch staff off and on over the API, and to list, add, change, remove, give and take roles made of any permissions. A new staff member MUST get an invitation that works once and for 3 days.
- **FR-006**: A module MUST be able to add its own step to the sign-in, such as a code from a phone, and its own rule that refuses a sign-in or a password. It MUST NOT be able to skip the password or another step, and no sign-in may exist before all steps are done.
- **FR-007**: Nobody MUST be able to give a permission that they do not have, or to change the address of somebody who has a permission that they do not have. Only an owner MUST be able to change an owner. Agents MUST NOT manage access.
- **FR-008**: An operator MUST be able to add an owner and to get a new code for any staff member at the command line, without email.
- **FR-009**: All these requests MUST be below `/v1/admin`, also signing in, which needs no permission.
- **FR-010**: Passwords, sign-ins and codes MUST NOT be in the database, the log or the audit record. The way to send messages MUST be replaceable, and no request may wait for it.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: With requests alone, an owner adds a staff member who can change coupon codes and nothing else.
- **SC-002**: While passwords are used and replaced at the same time, no sign-in with an old password works after the change.
- **SC-003**: After all kinds of requests, no secret is found in any table or in the log.
- **SC-004**: Recognising a staff member adds less than 1 millisecond to a request.
- **SC-005**: A module of about 50 lines adds a second step, without a change in `access` or in the framework.

## Assumptions

- There is no website for staff yet. The link in the email leads to an address that the shop sets.
- Staff keep using `/v1/admin` for everything, and signing in is there too. If a proxy closes it to the internet, staff who work from home need a VPN, also to sign in.
- A second step at sign-in, such as a code from a phone, is F30, a module of its own that uses FR-006, and a shop can configure it. It should come before a shop opens `/v1/admin` to the internet. Until then, the password and the role are the only protection there.
- Apps, agents and their keys stay as they are, without requests of their own.
- There is no permission for only creating or only deleting coupon codes. `promotion.edit` covers all changes.
- A staff member is never deleted, only switched off, because the audit record names them.
