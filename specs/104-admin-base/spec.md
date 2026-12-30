# Feature Specification: Basic admin

**Feature Branch**: `104-admin-base`

**Created**: 2026-12-30

**Status**: Built

**Map code**: W1. **Needs**: F19 (staff sign-in), F30 (second step), F21 (API description)

**Input**: "Keep the admin in the same repository", as four specs: the basic admin with sign-in, places for modules, products, and skills with agents. "Also, we should add Skills and Agents for building a new admin UI." This is the first of five specs. It is a separate app in the folder `admin/`: signing in, the frame of all pages, and the shared components.

## The five specs

| Code | Spec | Result |
|---|---|---|
| W1 | Basic admin, this one | Staff can sign in |
| W2 | [Places for modules](../105-admin-places/spec.md) | A module adds pages and panels without a change of the admin |
| W3 | [Products in the admin](../106-admin-products/spec.md) | Staff can find, add and edit products, on pages that use W2 |
| W4 | [Skills for changing the admin](../107-admin-skills/spec.md) | A developer and their AI tool add something in the right way |
| W5 | [Skills for a new admin UI](../108-admin-ui-skills/spec.md) | The same for whole new pages, and for a shop with its own admin |

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Staff sign in (Priority: P1)

A staff member opens the admin, and enters the email address, the password and maybe a code from the phone.

**Independent Test**: sign in with and without a phone, against a real shop.

**Acceptance Scenarios**:

1. **Given** a staff member with a phone, **When** they enter the password and the code, **Then** they see the start page with their name.
2. **Given** a role that needs a phone, and none is set up, **When** they sign in, **Then** the admin helps to set one up, and shows the spare codes once.
3. **Given** a sign-in that has ended, **When** they do something, **Then** they sign in again and are back on the same page, and their text in a form is still there.

### User Story 2 - Everybody sees only what they may do (Priority: P1)

Somebody who counts stock does not need the page for roles.

**Independent Test**: sign in with different roles.

**Acceptance Scenarios**:

1. **Given** a role with only `inventory.view`, **When** they look at the menu, **Then** pages for other permissions are not there.
2. **Given** the address of such a page, **When** they open it, **Then** the admin says which permission is missing.

### User Story 3 - A developer finds each component (Priority: P2)

Pages look and work the same because they use the same parts.

**Independent Test**: open the page with all components, and use each with the keyboard.

**Acceptance Scenarios**:

1. **Given** the page with all components, **When** a developer opens it, **Then** each one is there with examples: empty, loading, wrong and switched off.

### Edge Cases

- **A request that is sent twice, because the network failed**: the change is done once, with the same retry key.
- **The shop does not answer**: the admin says so and tries again only for reading.
- **A forgotten password and an invitation**: the links from the emails lead to a page of the admin.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Staff MUST be able to sign in with all steps that the shop asks for, to sign out, to set a new password, and to accept an invitation.
- **FR-002**: The admin MUST use only the API that everybody can use, through the client of F21. It MUST NOT have a request of its own in the backend.
- **FR-003**: The menu, the pages and the buttons MUST follow the permissions of the person. This only helps people, and the API still decides.
- **FR-004**: There MUST be shared components for all pages: buttons, fields, forms, tables with pages, dialogs, messages, and the states empty, loading and error.
- **FR-005**: A form MUST show each problem of the API at its field, and MUST NOT lose what somebody has written.
- **FR-006**: Everything MUST work with the keyboard alone and with a screen reader, by WCAG 2.2 AA, and on a phone from 360 pixels.
- **FR-007**: All texts MUST be in one place for each language. It begins with English. Times and money MUST be shown by one shared function each.
- **FR-008**: A page MUST show all components with examples, and a guide MUST say when to use which one.
- **FR-009**: The admin MUST be plain files that any web server can give out, and MUST load nothing from other companies. It MUST work with a strict content security policy.
- **FR-010**: Each change on GitHub MUST check the types against the API, and MUST test signing in with a real shop in a browser.

### Key Entities

- **Page**: an address with a title, a permission and content.
- **Component**: a part of pages with one look and one behaviour.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: The first page can be used within 2 seconds on a usual office computer, and has less than 300 kB of compressed code.
- **SC-002**: Automatic checks find no mistake of accessibility on any page.
- **SC-003**: If a field of the API that the admin uses changes, the checks fail in the same pull request.

## Assumptions

- **The admin and the API have the same web address.** The API does not accept requests from other addresses, and this is safer. So the web server gives out the admin and passes `/v1/admin` on. The guide has an example.
- The admin is a separate app in the same repository, as decided. A shop can replace it.
- **It is built with React, TypeScript, Vite and TanStack** (Router, Query, Table, Form, and Virtual for long lists), as decided on 2026-12-30. Next.js was refused for the admin: it needs a server of its own, and staff sign in first, so pages from a server bring little. Modules write their pages with the same, so a later change would be work for every shop.
- The start page is simple. Numbers and charts come later.
- There is a list of staff, to show a page with a permission and a table. Changing staff, roles and settings are pages of later specs.
- What happens if two people change the same record is in W3, the first spec with such a page.
