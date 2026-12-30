# Feature Specification: Skills for changing the admin

**Feature Branch**: `107-admin-skills`

**Created**: 2026-12-30

**Status**: Built, not measured with an AI tool yet

**Map code**: W4. **Needs**: W2, W3

**Input**: "Keep the admin in the same repository", as four specs: the basic admin with sign-in, places for modules, products, and skills with agents. "Also, we should add Skills and Agents for building a new admin UI." Developers and their AI tools add something to the admin in the right way. The project ships skills and an agent for this.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - An AI tool adds a page or a part (Priority: P1)

A developer asks for a page with all gift cards.

**Independent Test**: give the task to an AI tool in a new project, with and without the skills.

**Acceptance Scenarios**:

1. **Given** a project with the skills, **When** the developer asks for a page of a module, **Then** the tool uses W2, the shared components and the client, and the checks pass.
2. **Given** a wish that no place allows, **When** the developer asks for it, **Then** the skill says so, and does not change the code of the admin.

### User Story 2 - A review finds what is wrong (Priority: P1)

An agent looks at a change before people do.

**Independent Test**: give it changes with known mistakes.

**Acceptance Scenarios**:

1. **Given** a change that goes around the client, or shows a button without a permission, **When** the agent looks at it, **Then** it names the file, the line and the rule.

### User Story 3 - The skills are where the shop is (Priority: P2)

Developers work in their own project.

**Independent Test**: install them in a new project.

**Acceptance Scenarios**:

1. **Given** a new project, **When** the developer runs one command, **Then** the skills and the agent are there, and fit the version of the platform.

### Edge Cases

- **The platform has a newer version**: the command says which skills are old, and does not write over changes of the shop.
- **A developer without an AI tool**: the guides say the same.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: There MUST be skills for: a page of a module, a part for each kind of place, a call of the API with permission and errors, and a test.
- **FR-002**: There MUST be an agent that reviews a change of the admin. It MUST check the places, the permissions, the keyboard, the texts, and whether an upgrade will work.
- **FR-003**: The agent MUST only read, and MUST name a rule of a guide for each finding.
- **FR-004**: Each skill MUST have an example that is built and tested with every change of the platform.
- **FR-005**: Skills MUST point to the guides and MUST NOT repeat them.
- **FR-006**: One command MUST put the skills and the agent into a project, and MUST be able to renew them.
- **FR-007**: The skills MUST be in an open form that more than one AI tool can read.
- **FR-008**: Skills and agents MUST NOT contain secrets, and MUST NOT send anything to another service.

### Key Entities

- **Skill**: steps for one kind of task, with an example.
- **Agent**: a reviewer with one job.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: For each of 5 tasks, an AI tool with the skills makes a change that passes all checks in at least 4 of 5 tries. The number without the skills is written next to it.
- **SC-002**: The agent finds at least 9 of 10 known mistakes, and has at most 1 wrong finding in 10 good changes.

## Assumptions

- The shop and the admin work without any AI tool (constitution, principle V).
- The tasks for measuring are run by people before a release, and not with each change, because each run costs money.
