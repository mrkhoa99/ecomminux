# Feature Specification: Identity and Permissions

**Feature Branch**: `006-identity-permissions`

**Created**: 2026-12-25

**Status**: Approved

**Map code**: F6. **Needs**: F3 (commands), F4 (change log), F5 (safe retries)

**Input**: User description: "A person, app or agent can do only what its scopes allow."

## User Scenarios & Testing *(mandatory)*

Today, any code that can run a command can run every command. With this spec, each request has a **caller**: a staff
member, an app or an AI agent. A caller can do only what its **permissions** allow, such as `catalog.edit`. The check
is the same for all of them, and it is made in code, never by a prompt.

The users of this spec are shop owners, who give access, and developers, who write commands.

### User Story 1 - Allow only what was given (Priority: P1)

A shop owner gives a staff member the role "Catalog editor". They can edit products, but cannot refund an order.

**Why this priority**: every later module needs this check. Adding it afterwards would leave gaps.

**Independent Test**: run commands as callers with different permissions, and compare the results and the saved data.

**Acceptance Scenarios**:

1. **Given** a caller with the needed permission, **When** they run a command, **Then** it is done.
2. **Given** a caller without it, **When** they run the command, **Then** it is refused before any change, and the error names the missing permission.
3. **Given** a developer who forgets to say which permission a new command needs, **When** they build or start the project, **Then** it stops with a message that names the command.
4. **Given** a caller whose role was taken away, **When** they send their next request, **Then** the old role no longer counts.

---

### User Story 2 - Connect an app or an AI agent (Priority: P1)

A shop owner connects a stock system, or an AI agent that improves product texts. Each one gets its own **access key**
and only the permissions it needs.

**Why this priority**: apps and agents are central to the platform, and an agent with too much access is its largest risk.

**Independent Test**: create an app and an agent, use their keys, then change the access of the person behind the agent.

**Acceptance Scenarios**:

1. **Given** a new app, **When** the owner creates its access key, **Then** the key is shown once, and requests with it count as that app.
2. **Given** an agent that works for a staff member, **When** it runs a command, **Then** it needs the permission itself, and so does the staff member.
3. **Given** an agent, **When** the staff member it works for is switched off, **Then** the agent is refused too.
4. **Given** a key that is unknown, expired or cancelled, **When** it is used, **Then** the request is refused, and the answer does not say which of the three it was.

---

### User Story 3 - Manage access safely (Priority: P2)

A shop owner creates staff members and roles. Nobody can use this to gain more access than they have.

**Why this priority**: the check is only as good as the way permissions are given. The first two stories can be shown with prepared data.

**Independent Test**: try to gain access, and to lock everyone out, as callers with different permissions.

**Acceptance Scenarios**:

1. **Given** a new shop with no staff, **When** the operator creates the first owner from the command line, **Then** that owner can give access to others.
2. **Given** a staff member who can manage staff but cannot refund, **When** they try to give anyone the refund permission, **Then** it is refused.
3. **Given** two owners who remove each other at the same moment, **When** both requests end, **Then** at least one active owner is left.

### Edge Cases

- A command that uses other commands: only the outer command is checked. Placing an order must not need the permission to change stock by hand.
- A request sent again with a retry key after the caller lost access: it is refused, and the first answer is not given.
- Access is taken away while a command is running: that command may finish. The next one is refused.
- Commands that anyone may run, such as adding to a cart: the developer must mark them as public. Forgetting to mark them never makes them public.
- Work that the platform does itself, such as a scheduled job: its caller is the system, with the name of the job. No request from outside can be the system.
- An agent works for an owner and tries to create an app: it is refused. The app would have no expiry date and no staff member behind it, so the agent could escape its own limits.
- A staff member creates a key for an app that can do more than they can: it is refused, because they could then act as that app.
- A module is removed and a role still contains its permission: the role keeps working, and the unknown permission allows nothing.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Every command MUST run for one known caller: a staff member, an app, an agent, the system, or a visitor who has not signed in.
- **FR-002**: Every command MUST name the permission it needs, or be marked as public. A project with a command that does neither MUST NOT start.
- **FR-003**: The platform MUST check the permission before every command and before giving a saved answer. A refused request MUST change nothing.
- **FR-004**: Modules MUST be able to declare their own permissions, each with a short description for the shop owner.
- **FR-005**: Permissions MUST be given through roles, which are named groups of permissions. A caller can have several roles.
- **FR-006**: An agent MUST work for one named staff member and have an expiry date. It MUST be allowed only what both it and that staff member are allowed.
- **FR-007**: Apps and agents MUST prove who they are with an access key. The platform MUST show a key only once, MUST NOT save the key itself, and MUST let staff cancel it.
- **FR-008**: Switching off a caller, cancelling a key or changing a role MUST apply to every request that starts afterwards, on every running copy of the platform.
- **FR-009**: A caller MUST NOT give anyone a permission that the caller does not have, and an agent MUST NOT manage access at all. The last active owner MUST NOT be removed or switched off, and only an owner can change an owner.
- **FR-010**: Code that reads data MUST be able to use the same check, with the same callers and permissions.

### Key Entities

- **Caller**: who a request comes from. It has an ID that never changes and is never used again for someone else.
- **Permission**: a named right that a module declares, such as `orders.refund`.
- **Role**: a named group of permissions. "Owner" is built in and has all of them, including those of modules added later. Only staff can be owners.
- **Access key**: a secret text that proves which app or agent is calling. A caller can have two, so that one can be replaced without a break.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: In a test of every kind of caller with every combination of the sample permissions, no command runs that should be refused, and none is refused that should run.
- **SC-002**: While 1,000 requests are sent to two running copies, access is taken away. No request that starts afterwards is allowed.
- **SC-003**: In 1,000 attempts by two owners to remove each other at the same moment, an active owner is always left.
- **SC-004**: No access key can be found in the database or the logs after the tests.
- **SC-005**: The check adds less than 1 millisecond to a typical command.

## Assumptions

- **Staff passwords and sign-in are not in this spec.** They become a new spec, F19. Until then, a test or the command line names the staff member.
- Shoppers' accounts belong to U1. Whether an order belongs to a shopper is checked by the order module, not by a permission.
- F7 records who did what. F9 decides how an access key is sent over HTTP, and makes every endpoint name its permission.
- Limits such as "refunds up to 100 EUR", spending limits and human approval belong to the later agent specs.
- Limiting staff to certain websites is not included. It needs the markets and channels of C4.
- After an old backup is restored, access is as it was at that time. Keys cancelled since then work again until somebody cancels them.
- A permission can only allow. There is no "deny" rule, because a mix of both is hard to understand.
- **Changed by [spec 069](../069-access-module/spec.md)**: staff, apps, agents, roles and keys belong to the module `access`. The rules are the same.
- The design is our own. Contributors do not look at Medusa's proprietary `rbac` module (constitution, principle VIII).
