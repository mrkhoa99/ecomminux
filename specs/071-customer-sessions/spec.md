# Feature Specification: Sessions in the module `customer`

**Feature Branch**: `071-customer-sessions`

**Created**: 2026-12-29

**Status**: Written without separate approval. The maintainer agreed to the rule and asked for this work

**Map code**: F27. **Needs**: U1 (customer accounts), F26 (access as a module)

**Input**: User description: "continue with the sessions module". It follows the rule of the constitution, 1.3.0: features that people manage, and their tables, belong to modules.

## User Scenarios & Testing *(mandatory)*

The module `customer` has the accounts, but the framework keeps the list of who is signed in. This list moves to the module. The framework only asks it "whose session is this?" and "is it still open?".

### User Story 1 - Everybody stays signed in (Priority: P1)

An operator updates a shop. Customers who are signed in do not notice it.

**Why this priority**: otherwise all customers must sign in again, and some leave.

**Independent Test**: fill a database with the version before, update it, and use each session.

**Acceptance Scenarios**:

1. **Given** open and expired sessions, **When** the new version starts, **Then** each open one belongs to the same customer until the same time, and each expired one is refused.
2. **Given** a session from before the update, **When** the customer signs out with it, **Then** it does not work any more.

---

### User Story 2 - Without an answer, nobody is signed in (Priority: P1)

The module is missing, fails or is too slow. Nobody becomes a customer by that, and visitors can still shop.

**Why this priority**: a mistake here shows the orders and addresses of one customer to another.

**Independent Test**: a project without the module, one whose module fails, and one whose module never answers.

**Acceptance Scenarios**:

1. **Given** a project without the module, **When** somebody sends a session, **Then** they are refused, and a visitor is not.
2. **Given** a module that gives an error or no answer in time, **When** a customer sends a command, **Then** nothing is saved.
3. **Given** a module that says yes to everything, **When** a customer sends a command for staff, **Then** it is refused.

### Edge Cases

- A session ends between two commands, or between a command and its repeat: the next one is refused.
- Somebody sends the access key of an app: this module never sees it.
- Two modules that sign customers in: the program does not start.
- A copy of the old version still runs during the update: it refuses customers with an error, because its table is gone.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The framework MUST NOT read or write a table of sessions.
- **FR-002**: The framework MUST ask the module before each command of a customer, as a part of its transaction, and before each read that needs a permission.
- **FR-003**: Without a module, after an error, and without an answer in time, a customer MUST be refused. Visitors MUST NOT be affected.
- **FR-004**: The framework MUST decide by itself that a customer has no permission.
- **FR-005**: The module MUST get only texts that begin like a session, and never the key of an app or agent. The module for staff MUST NOT get sessions.
- **FR-006**: The update MUST keep all sessions, with their customer and the time when they end.
- **FR-007**: Signing in, signing out and choosing a new password MUST work as in U1, with the same requests and answers.
- **FR-008**: Two modules with sessions MUST stop the start.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: After an update, 100% of the open sessions work.
- **SC-002**: No file of the framework names a table of sessions, except the storage change that once made it.
- **SC-003**: With two million sessions, recognising a customer adds less than 1 ms to a request, as in U1.
- **SC-004**: A command of a visitor needs no more trips to the database than before. One of a customer needs one more.

## Assumptions

- Sign-in of staff comes with F19, in the module `access`, and keeps its own list.
- The update needs a moment without the shop, like that of F26.
