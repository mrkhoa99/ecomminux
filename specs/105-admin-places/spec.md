# Feature Specification: Places for modules in the admin

**Feature Branch**: `105-admin-places`

**Created**: 2026-12-30

**Status**: Draft

**Map code**: W2. **Needs**: W1, F18 (create a module)

**Input**: "Keep the admin in the same repository", as four specs: the basic admin with sign-in, places for modules, products, and skills with agents. "Also, we should add Skills and Agents for building a new admin UI." A module for gift cards brings its own pages, and nobody changes the code of the admin for it.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A module adds a page (Priority: P1)

A developer writes a page in the folder of the module.

**Independent Test**: add a module with a page, build the admin, and open it.

**Acceptance Scenarios**:

1. **Given** a module with the folder `admin/`, **When** the admin is built, **Then** the page is in the menu, for people with its permission.
2. **Given** the module is taken out of the shop, **When** the admin is built again, **Then** nothing of it is left.

### User Story 2 - A module adds something to a page (Priority: P1)

Gift cards need a panel on the page of an order.

**Independent Test**: add a panel, a column, a field and a button to a page.

**Acceptance Scenarios**:

1. **Given** a panel for a place on a page, **When** staff open the page, **Then** the panel gets the record of the page, and is where its order says.
2. **Given** a panel with a mistake in its code, **When** staff open the page, **Then** only the panel shows an error, and the page works.

### User Story 3 - An upgrade breaks nothing silently (Priority: P1)

The admin changes, and the modules of a shop must still fit.

**Independent Test**: rename a place, and build with an old module.

**Acceptance Scenarios**:

1. **Given** a place that does not exist, **When** the admin is built, **Then** it stops, and names the module and the place.
2. **Given** a place that will end, **When** the admin is built, **Then** a warning names the new one.

### Edge Cases

- **Two modules add a page with the same address**: the build stops and names both.
- **Two modules add to the same place**: both are shown, in a clear order.
- **Somebody has no permission for a panel**: it is not shown, and nothing of it is loaded.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: A module MUST be able to add pages with an address below its own name, a title, a permission, and a place in the menu.
- **FR-002**: A page MUST be able to name places. There MUST be five kinds: panels, columns of a list, filters, fields of a form, and actions.
- **FR-003**: A place MUST have a name that begins with its module, a description, and the type of what it gives to the parts in it.
- **FR-004**: What a module adds MUST live in the folder of the module, and MUST be found when the admin is built. No other file may need a change.
- **FR-005**: The types MUST be checked when the admin is built. An unknown place and two equal addresses MUST stop the build.
- **FR-006**: A part with a mistake MUST NOT break the page around it.
- **FR-007**: Added parts MUST use the same components, client and languages as the admin, from one package that has a version.
- **FR-008**: A command MUST list all places, and what is in them.
- **FR-009**: A place MUST NOT be removed before the next major version, and MUST name the new one until then.
- **FR-010**: The code of the parts MUST be loaded only when a page needs it. Code from outside MUST NOT be loaded while the admin runs.

### Key Entities

- **Place**: a named position on a page.
- **Part**: what a module puts into a place.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A developer adds a page with a list in less than 50 lines, and a panel in less than 20.
- **SC-002**: 20 modules with a page each make the first page not more than 10 kB larger.

## Assumptions

- Parts are added when the admin is built, as in Medusa. Loading them later would let others put code into the browser of staff.
- Medusa lets staff move the panels. Here, the order is in the code, until somebody needs more.
- The pages of our own modules use the same places, and W3 proves it.
