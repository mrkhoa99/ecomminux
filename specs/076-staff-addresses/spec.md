# Feature Specification: Addresses for staff

**Feature Branch**: `076-staff-addresses`

**Created**: 2026-12-29

**Status**: Done. Written without separate approval. The maintainer asked for this work

**Map code**: C18. **Needs**: C17 (channel codes)

**Input**: User description: "do we need to build a separate API for admin, staff and customer?" The answer was one API with two groups of addresses. And: "only staff and admin can update the settings, coupon codes, etc."

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Close the management to the internet (Priority: P1)

An operator allows `/v1/admin` only from the office. Shoppers see no difference.

**Why this priority**: a stolen access key is worth less if it works only from the office.

**Independent Test**: refuse everything below `/v1/admin`, and buy something as a guest.

**Acceptance Scenarios**:

1. **Given** a proxy that refuses `/v1/admin`, **When** a guest searches, orders and pays, **Then** everything works. So do the messages of payment companies.
2. **Given** the same proxy, **When** somebody sends a request that needs a permission, **Then** it never reaches the platform.

---

### User Story 2 - See at once which requests are for shoppers (Priority: P1)

A developer of a storefront needs only the addresses without `admin`.

**Why this priority**: today `/v1/sales/orders` is for staff and `/v1/sales/my-orders` for shoppers, and only the contract says so.

**Independent Test**: compare the address of every endpoint with its permission.

**Acceptance Scenarios**:

1. **Given** an endpoint that needs a permission, **When** the program starts, **Then** its address is below `/v1/admin`, without a word from the module.
2. **Given** an old address of staff, **When** somebody calls it, **Then** the answer is 404.

---

### User Story 3 - Nobody opens a request by mistake (Priority: P2)

A developer writes `Public` where a permission belongs. A test names the request before it is merged.

**Why this priority**: the permission is still written by hand, and one word opens it to everybody.

**Independent Test**: make the coupon codes public, and run the tests.

**Acceptance Scenarios**:

1. **Given** the list of all public requests of the shop, **When** a request is added to them, **Then** a test fails until somebody adds it to the list.

### Edge Cases

- **A module with the name `admin`**: the program does not start.
- **An upload of a file**: it needs a permission, so it is for staff. Reading a file stays public.
- **Staff who use a public request**, such as a cart: as before.
- **A visitor who calls an address of staff**: 401 or 403, as today, and not 404.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Every endpoint that needs a permission MUST be at `/v1/admin/<module>/...`, and every public one at `/v1/<module>/...`.
- **FR-002**: The framework MUST choose this by the permission. A module MUST NOT be able to choose it.
- **FR-003**: Requests that send a file MUST be below `/v1/admin` too.
- **FR-004**: The permission MUST be checked as before. The address alone MUST NOT allow anything.
- **FR-005**: The old addresses of staff MUST answer 404.
- **FR-006**: A module MUST NOT have the name `admin`.
- **FR-007**: A test MUST compare all public requests of the shop with a list in the repository.
- **FR-008**: The guide for operators MUST show how a proxy allows `/v1/admin` only from some networks.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A guest can find, order and pay with everything below `/v1/admin` refused.
- **SC-002**: No module needs a change of its code for its addresses.
- **SC-003**: All guides and contracts have the new addresses.

## Assumptions

- Owners, staff, apps and agents share these addresses. What each may do is decided by their permissions.
- Everything stays in one program and on one port. Whoever wants two can run two copies behind the proxy.
- Version 1 changes, because no real shop uses it yet.
- Changing coupon codes and settings already needs a permission. This does not change.
