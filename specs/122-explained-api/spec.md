# Feature Specification: The API explains itself

**Feature Branch**: `127-explained-api`

**Created**: 2027-01-02

**Status**: Built

**Map code**: F37. **Needs**: F21 (API description), F9 (HTTP API)

**Input**: "I want to know how agents will call tools. I think we should design our API parameters flexible enough for agents to know the patterns." And: "Yes, write the first spec and start building it", about descriptions, one vocabulary and personal fields.

Today only 2 of 239 requests say what they do, 89 of 186 fields in addresses are not explained, and the same idea has several names. An agent, and a new developer too, has to guess.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Find the right request (Priority: P1)

An agent or a developer reads the description, and knows what each request does and what each field of its address means.

**Independent Test**: read the description of a shop with all modules, and look for a request or a field without an explanation.

**Acceptance Scenarios**:

1. **Given** a shop with all modules, **When** its description is read, **Then** every request says in one sentence what it does.
2. **Given** a new endpoint without this sentence, **When** the program is built, **Then** it does not compile.
3. **Given** any request that reads, **When** its description is read, **Then** every field of the address is explained, and fixed words and limits are there for programs too.

### User Story 2 - Learn a pattern once (Priority: P1)

Who knows the filters of one list can guess those of another.

**Independent Test**: compare the names and types of all fields in addresses.

**Acceptance Scenarios**:

1. **Given** two requests with the same name of a field, **When** they are compared, **Then** the field has the same type in both.
2. **Given** a new field with another name for a known idea, such as `since` or `query`, **When** the tests run, **Then** one fails and names the right word.

### User Story 3 - Know what is about a person (Priority: P1)

A program that gives answers to an AI model can remove personal data, without knowing each module.

**Independent Test**: read the description of all answers, and look for names, addresses and the like.

**Acceptance Scenarios**:

1. **Given** the answer of any request, **When** it has the name, the contact or the address of a person, **Then** the description marks these fields.
2. **Given** a new field such as `email` or `phone` without a mark, **When** the tests run, **Then** one fails and names the field.

### Edge Cases

- **A name of a product or a channel** is not personal. Only the name of a person is.
- **A field that a module does not describe**, such as free JSON, counts as personal until somebody has looked at it.
- **The country** is not marked: reports need it, and alone it says nothing about a person.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Every endpoint MUST have one sentence that says what it does, and MUST NOT compile without it. The description MUST show it.
- **FR-002**: Every field in the address of a read MUST be explained in the description.
- **FR-003**: Fixed words and limits of these fields MUST be in the description in a form for programs, and MUST be what the shop accepts.
- **FR-004**: The names MUST follow one vocabulary: `find` for a text that somebody looks for, `from` and `until` for days, `from_time` and `until_time` for exact times, `at` for one moment, `state`, `by`, `sort`, `limit` and `after`.
- **FR-005**: The same name MUST have the same type in all requests.
- **FR-006**: The description MUST mark the fields of answers that have the name, the contact or the address of a person, and fields without a known form.
- **FR-007**: Tests MUST check FR-001 to FR-006 for a shop with all modules.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: All requests have their sentence, and no field in an address of a read is without an explanation.
- **SC-002**: The admin, the storefront and the agents work as before.

## Assumptions

- The mark only informs. Removing these fields before an AI model is the work of the next spec, and permissions stay as they are.
- Names, contacts and addresses inside free texts, such as the note of a stock change, are not found.
- Names in the address, such as `{id}`, stay. So do IDs of markets beside codes of channels: each says in its text which one it is.
- Fields of bodies are not part of this spec, because agents of staff only read.
