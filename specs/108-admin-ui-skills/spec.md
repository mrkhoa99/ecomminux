# Feature Specification: Skills for a new admin UI

**Feature Branch**: `108-admin-ui-skills`

**Created**: 2026-12-30

**Status**: Built, not measured with an AI tool yet

**Map code**: W5. **Needs**: W1, W4

**Input**: "Keep the admin in the same repository", as four specs: the basic admin with sign-in, places for modules, products, and skills with agents. "Also, we should add Skills and Agents for building a new admin UI." This is for developers who build whole new pages, or an admin of their own instead of ours.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - New pages that fit in (Priority: P1)

A shop needs a page that no list or form covers, such as a plan of its warehouse.

**Independent Test**: give three such tasks to an AI tool.

**Acceptance Scenarios**:

1. **Given** a wish in words, **When** the developer asks for the page, **Then** the skill first asks what people do there, chooses a form of page, and uses the shared components.
2. **Given** a component that does not exist, **When** the page needs it, **Then** the skill builds it with all states and adds it to the page with all components.

### User Story 2 - An admin of their own (Priority: P2)

A shop wants its own app, with our API.

**Independent Test**: build a small app with sign-in and one list.

**Acceptance Scenarios**:

1. **Given** an empty app, **When** the developer uses the skill, **Then** signing in with all steps, permissions, pages, retry keys and problems work as in ours.

### User Story 3 - An agent looks at the page (Priority: P1)

It opens the page in a browser and uses it.

**Independent Test**: give it pages with known mistakes.

**Acceptance Scenarios**:

1. **Given** a page that cannot be used with the keyboard, or that is broken on a phone, **When** the agent looks at it, **Then** it says where, with a picture and the steps.

### Edge Cases

- **A design from somewhere else**: the skill keeps the shared components, and says what does not fit.
- **A shop without a browser for the agent**: the agent says that it could not look, and does not say that all is well.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: There MUST be a skill for planning a page: who uses it, how often, and which form fits, such as list, detail, steps or board.
- **FR-002**: There MUST be a skill for a new component, with all its states, the keyboard, a screen reader and small screens.
- **FR-003**: There MUST be a skill for an app of one's own, with signing in, permissions, pages of lists, retry keys, versions and problems.
- **FR-004**: It MUST say which packages of our admin can be used in another app.
- **FR-005**: There MUST be an agent that opens a page in a browser and checks the look, the keyboard, small screens, long texts, and the states empty, loading and error.
- **FR-006**: The agent MUST use a shop for tests, and MUST NOT change a real one.
- **FR-007**: The rules of FR-003 to FR-008 of W4 MUST count here too.

### Key Entities

- **Form of a page**: list, detail, steps, board or overview, with rules for when each one fits.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: An app of one's own with sign-in and one list passes the same tests for signing in as our admin.
- **SC-002**: The agent finds at least 9 of 10 known mistakes on test pages.

## Assumptions

- Skills cannot replace a designer for a completely new look. They keep pages usable and alike.
