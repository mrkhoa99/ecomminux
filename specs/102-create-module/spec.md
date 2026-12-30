# Feature Specification: Create a module

**Feature Branch**: `102-create-module`

**Created**: 2026-12-30

**Status**: Built. Written without separate approval

**Map code**: F18. **Needs**: F9 (HTTP API rules), F11 (hooks)

**Input**: One command creates a new module that starts and passes its tests.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A module in one step (Priority: P1)

A developer wants to add gift cards, and begins with something that works.

**Independent Test**: create a module in this project, run its tests, and start the shop.

**Acceptance Scenarios**:

1. **Given** the project, **When** the developer runs the command with `gift_cards`, **Then** the module passes its tests, its formatting and Clippy.
2. **Given** the new module, **When** the shop starts, **Then** the module is ready, and its requests need a permission.

### User Story 2 - Nothing is damaged (Priority: P1)

**Independent Test**: use wrong and taken names, a shop with another form, and a file that cannot be written.

**Acceptance Scenarios**:

1. **Given** a name that is taken by a module or a library, **When** it is used, **Then** it is refused and no file changes.
2. **Given** a file that cannot be written, **When** the command has already written others, **Then** all are as before.

### Edge Cases

- **Started in a folder inside the project**: it finds the project.
- **A long name**: lines break in other places, so the new files are formatted.
- **`rustfmt` is not installed**: the module is created, and the command says what to run.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: One command MUST create a module with a table, a change, a list, permissions and tests, and MUST add it to the shop.
- **FR-002**: The new module MUST pass its tests without another change.
- **FR-003**: The command MUST need no database and no network.
- **FR-004**: A name that the platform, Rust or the project does not allow MUST be refused with a reason.
- **FR-005**: The command MUST do everything or nothing, and MUST NOT write over an existing module.
- **FR-006**: What the command creates MUST be tested with every change of the platform.
- **FR-007**: The command MUST say what to do next.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A developer needs one command, and no line of code, until the tests of the new module pass.

## Assumptions

- The project has the form of this repository: `modules/`, and the list in `shop/src/lib.rs`.
- It does not create a hook, a job or a setting. The guides show how to add them.
