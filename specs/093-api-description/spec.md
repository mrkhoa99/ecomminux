# Feature Specification: API description

**Feature Branch**: `093-api-description`

**Created**: 2026-12-30

**Status**: Built. Written without separate approval

**Map code**: F21. **Needs**: F9 (HTTP API)

**Input**: A program can read which endpoints exist, and a client library is made from it.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A program reads the API (Priority: P1)

A developer, a tool or an agent gets one description of all requests of this shop, with the inputs, the answers and the permissions.

**Independent Test**: describe a shop with all modules, and compare it with the requests that the server answers.

**Acceptance Scenarios**:

1. **Given** a shop with some modules, **When** its description is made, **Then** it has every request of these modules and no other.
2. **Given** a running shop, **When** a stranger asks for the description, **Then** nothing in it is only for staff.

### User Story 2 - A client library (Priority: P1)

A developer of a storefront uses the API from TypeScript. The editor knows every address and field.

**Independent Test**: make the client, and use it with a real shop.

**Acceptance Scenarios**:

1. **Given** the client, **When** a needed field is missing, **Then** it does not compile.
2. **Given** a change, **When** the developer sends it, **Then** the client adds a retry key, and only where the API takes one.

### User Story 3 - The description stays right (Priority: P1)

**Independent Test**: change a type so that its description is wrong, and run the tests of its module.

**Acceptance Scenarios**:

1. **Given** a new endpoint without a description, **When** the program is built, **Then** it does not compile.
2. **Given** an answer that differs from its description, **When** any test gets this answer, **Then** the test fails.

### Edge Cases

- **Two types with the same name**: in two modules, they stay apart. In one module, a test fails.
- **Files, lines and messages of companies**: they are described as they are, and not as JSON.
- **A message of a payment company** has its own form, so only the address is described.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: A shop MUST describe all requests of its modules in the form of OpenAPI 3.1, without a database.
- **FR-002**: The description MUST come from the types that read the input and write the answer.
- **FR-003**: An endpoint without a description MUST NOT compile.
- **FR-004**: The description MUST name the permission, the headers and the form of errors.
- **FR-005**: A running shop MUST give the public part to everybody, and MUST NOT show there what only staff can use.
- **FR-006**: The same shop MUST always give the same text, and the names of functions and types MUST NOT depend on other modules.
- **FR-007**: In development builds, each JSON input and answer MUST be compared with the description, and a difference MUST be an error. Release builds do not do this work.
- **FR-008**: There MUST be a client for TypeScript that is made from the description and handles retry keys.
- **FR-009**: Each change of the project MUST make the client and use it with a real shop.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: The description of the default shop has exactly the requests that the server answers.
- **SC-002**: All tests of all modules pass while each answer is compared.

## Assumptions

- The client is not published yet. Each project makes its own, because it has its own modules.
