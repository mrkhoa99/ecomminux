# Feature Specification: Access as a module

**Feature Branch**: `069-access-module`

**Created**: 2026-12-29

**Status**: Written without separate approval. The maintainer agreed to the rule and asked for this work

**Map code**: F26. **Needs**: F6 (identity and permissions), F25 (audit as a module)

**Input**: User description: "continue with the access module". It follows the rule of the constitution, 1.3.0: features that people manage, and their tables, belong to modules.

## User Scenarios & Testing *(mandatory)*

Staff, apps, agents, roles and access keys are a part of the framework today. They become the module `access`. The framework only asks it "do you know this caller, and may it do this?" before each command.

### User Story 1 - Nobody gains or loses access by the move (Priority: P1)

An owner updates a shop with staff, apps, agents, roles and keys. Everybody can do exactly what they could do before.

**Why this priority**: a mistake here opens the shop to strangers, or locks out the owner.

**Independent Test**: fill a database with the version before, update it, and compare what every caller may do.

**Acceptance Scenarios**:

1. **Given** callers of every kind, **When** the new version starts, **Then** each has the same ID, roles and permissions, and each key works or is refused as before.
2. **Given** a project with the module `audit`, **When** both modules are set up in either order, or one is added much later, **Then** the update works, and the rights to read the record stay.
3. **Given** a role that could manage access, **When** the new version starts, **Then** it still can.

---

### User Story 2 - Without an answer, nothing runs (Priority: P1)

The module is missing, fails or is too slow. Nobody gets in by that.

**Why this priority**: a check that is open when it fails is no check.

**Independent Test**: a project without the module, one whose module fails, and one whose module never answers.

**Acceptance Scenarios**:

1. **Given** a project without the module, **When** a staff member, app or agent sends a command, **Then** it is refused, and the log warns at each start.
2. **Given** a module that gives an error or no answer in time, **When** a command arrives, **Then** it does not run, and nothing is saved.
3. **Given** the same project, **When** a visitor uses a public command, **Then** it works.

---

### User Story 3 - Give access as before (Priority: P2)

An owner adds staff, connects an agent and replaces a key. An operator creates the first owner with `add-owner`.

**Why this priority**: the rules are the same as in F6. Only their place changes.

**Independent Test**: the tests of F6, with the new names.

**Acceptance Scenarios**:

1. **Given** the rules of F6, **When** callers with different permissions try to gain access or to lock everybody out, **Then** they are refused as before.
2. **Given** a new shop, **When** the operator types `add-owner --name Anna`, **Then** the output is the same as before.

### Edge Cases

- A command is sent again with its retry key after the caller lost access: it is refused, as before.
- A failed command of an agent: its audit entry still names the staff member.
- Access is taken away between two attempts of one command: the second attempt is refused.
- A module that answers for a visitor, a customer or the system: it is never asked about them.
- Two modules that decide about access: the program does not start.
- A copy of the old version still runs during the update: its commands fail, because its tables are gone.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The framework MUST NOT read or write a table of staff, apps, agents, roles or keys.
- **FR-002**: Before each command, and before each read that needs a permission, the framework MUST ask the module about staff, apps and agents. The question MUST be a part of the transaction of the command.
- **FR-003**: Without a module, after an error, and without an answer in time, the caller MUST be refused.
- **FR-004**: The framework MUST decide about visitors, customers and the system itself, with the same rules as before.
- **FR-005**: The update MUST keep all callers, roles, keys and permissions, in whichever order the modules are set up.
- **FR-006**: The commands MUST keep the rules of F6.
- **FR-007**: `add-owner` MUST be a command of the module, with the same options and output.
- **FR-008**: The audit record MUST still name the staff member behind each command, and the names of callers.
- **FR-009**: Two modules that decide MUST stop the start. None MUST be allowed, with a warning in the log.
- **FR-010**: A module MUST NOT be able to turn a key into a customer, a visitor or the system.

### Key Entities

- **Gatekeeper**: the module that knows staff, apps and agents. A project has one at most.
- Callers, roles, permissions and keys, as in F6.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: For every kind of caller with every combination of sample permissions, the decision before and after the update is the same.
- **SC-002**: No file of the framework names a table of access, except the storage change that once made it.
- **SC-003**: A command of a shopper needs no more trips to the database than before. One of staff, apps and agents needs at most one more.
- **SC-004**: The success criteria SC-001 to SC-004 of F6 still hold.

## Assumptions

- **Names change**: `kernel.manage_access` becomes `access.manage`, and `kernel.add_staff` becomes `access.add_staff`, and so on. Old audit entries keep the old names.
- Which permissions exist is known to the framework, because modules declare them there.
- Sessions of customers move with F27. Passwords and sign-in of staff come with F19, in this module.
- The update needs a moment without the shop, like that of F25.
