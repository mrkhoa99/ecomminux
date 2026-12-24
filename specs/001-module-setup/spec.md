# Feature Specification: Module Setup

**Feature Branch**: `001-module-setup`

**Created**: 2026-12-24

**Status**: Approved

**Map code**: F1. **Needs**: nothing

**Input**: User description: "Break the core modules into small specs. The first one gives every module a standard way to join the platform."

## User Scenarios & Testing *(mandatory)*

The users of this spec are developers, and operators who run the platform.

### User Story 1 - Add a module (Priority: P1)

A developer creates a module, adds it to the project's module list, and starts the platform. The
module's storage is created and the platform reports that the module is running.

**Why this priority**: every other spec is delivered as a module.

**Independent Test**: add a sample module to an empty project, start it, and check its status.

**Acceptance Scenarios**:

1. **Given** an empty database and a listed sample module, **When** the platform starts, **Then** the module's storage exists and its status is "ready".
2. **Given** a platform that has already started once, **When** it starts again, **Then** no storage change is repeated and existing data is unchanged.
3. **Given** module B needs module A, **When** the platform starts, **Then** A is set up before B, whatever their order in the list.

---

### User Story 2 - Understand a failed start (Priority: P2)

An operator starts a project that has a mistake. The platform stops and says which module has the
problem and why.

**Why this priority**: a platform that half starts can damage data.

**Independent Test**: start projects with one deliberate mistake each and read the message.

**Acceptance Scenarios**:

1. **Given** a module needs another that is not listed, **When** the platform starts, **Then** it stops before changing storage and names both modules.
2. **Given** two modules need each other, **When** the platform starts, **Then** it stops before changing storage and names the cycle.
3. **Given** a storage change fails, **When** the platform starts, **Then** that change leaves nothing behind, and the message names the module and the change.

---

### User Story 3 - Choose a role (Priority: P3)

An operator runs the same program to answer requests, to do background work, or to do both.

**Why this priority**: small shops need one process, and large shops scale the roles separately.

**Independent Test**: start each role and check what it reports.

**Acceptance Scenarios**:

1. **Given** the same project, **When** it starts in each role, **Then** it reports the role and runs only that role's work.
2. **Given** several copies start together on an empty database, **When** they are all running, **Then** each storage change was applied exactly once.

### Edge Cases

- Two modules have the same name: the platform stops and names them.
- A storage change that was already applied has since been edited: the platform stops and names it.
- The database is unavailable: the platform reports it and does not claim to be ready.
- A module is removed from the list: its data stays, and the platform does not delete it.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: A project MUST declare its modules in one list.
- **FR-002**: A module MUST declare a unique name, the modules it needs, and its storage changes.
- **FR-003**: The platform MUST check names and dependencies before it changes any storage.
- **FR-004**: The platform MUST set up modules in dependency order.
- **FR-005**: Each storage change MUST be applied exactly once, including when several copies start together.
- **FR-006**: A failed storage change MUST leave nothing behind and MUST stop the start.
- **FR-007**: Each module's storage MUST be separate and identifiable by the module's name.
- **FR-008**: The platform MUST NOT delete the data of a module that is no longer listed.
- **FR-009**: The platform MUST run in one of three roles: requests, background work, or both.
- **FR-010**: An operator MUST be able to see the role, the modules, and whether each is ready.

### Key Entities

- **Module**: a named part of the platform with its own storage and a list of modules it needs.
- **Storage change**: an ordered, permanent step that creates or alters one module's storage.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A developer can add a working sample module in under 15 minutes by following the guide.
- **SC-002**: In 100 starts with 5 copies at once, every storage change is applied exactly once.
- **SC-003**: Every mistake listed in this spec gives a message that names the module at fault.
- **SC-004**: A new developer needs the program and one database, and no other service.

## Assumptions

- Modules are chosen when the project is built. Adding one while the platform runs is out of scope.
- Undoing a storage change is out of scope. A mistake is corrected with a new change.
- Requests and background jobs have no real content yet. Specs F8 and F9 add it.
