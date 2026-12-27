# Feature Specification: Replaceable services

**Feature Branch**: `040-replaceable-services`

**Created**: 2026-12-27

**Status**: Written without separate approval. The maintainer asked for this

**Map code**: F12. **Needs**: F1 (modules)

**Input**: User description: "A module replaces a named service, and two replacements stop the start."

## User Scenarios & Testing *(mandatory)*

Some parts of a shop are done in a completely different way from shop to shop. One calculates tax with a table, and another asks a tax
company. A hook (F11) can only refuse, or adjust a result. Here, the whole calculation must be another one.

With this spec, a module can offer such a part as a named **service**, with its own implementation. Another module can bring a
**replacement**. Then the whole shop uses the replacement, and no other module notices.

The users of this spec are module developers, and operators who want to know what runs in their shop. The first services come with tax
(T1), shipping rates (S1) and payment (Y1).

### User Story 1 - Replace a service without editing its module (Priority: P1)

A developer writes a module with another tax calculation. The tax module is not changed, and neither is the cart that asks it.

**Why this priority**: it is what the spec is for.

**Independent Test**: a sample project with and without a module that replaces a service.

**Acceptance Scenarios**:

1. **Given** a service that nobody replaces, **When** it is used, **Then** the implementation of its owner answers.
2. **Given** a module with a replacement, **When** the service is used, in a command or while reading, **Then** always the replacement answers.
3. **Given** the same modules in any order, **When** the program runs, **Then** the same implementation answers.

---

### User Story 2 - Two replacements stop the start (Priority: P1)

An operator adds a second tax module and forgets the first one. The shop must not choose one of them by itself.

**Why this priority**: a silent choice means wrong tax, and nobody notices for months.

**Independent Test**: start a sample project with two replacements for one service.

**Acceptance Scenarios**:

1. **Given** two modules that replace the same service, **When** the program starts, **Then** it stops before any storage changes, and the message names the service and both modules.
2. **Given** a replacement for a service that no module offers, **When** the program starts, **Then** it stops in the same way, and the message names the module and the service.

---

### User Story 3 - See what is used (Priority: P2)

The tax looks wrong. The operator asks which module calculates it.

**Why this priority**: the first two stories work without it, but finding a mistake is hard.

**Independent Test**: ask for the list, and compare it with what answers.

**Acceptance Scenarios**:

1. **Given** a project, **When** an operator asks for the list, **Then** it shows each service, what it does, and the module that replaces it, if there is one. This also works without a database.
2. **Given** a replaced service, **When** the program starts, **Then** the log names the service and the module.
3. **Given** a replacement for a service that will end, **When** the program starts, **Then** it still works, and a warning names the module, the service and what to use instead.

### Edge Cases

- One module replaces the same service twice: the program does not start.
- A replacement fits another service with the same name but another form: the program does not start. Normally, it cannot even be built.
- A module uses a service that its owner forgot to list: the work fails, and nothing is saved. Otherwise its replacement would silently never be used.
- A replacement wants the implementation of the owner for some cases: it can use it if the owner offers it to others. The platform does nothing for this.
- Several copies of the program run: each has its own implementation, created once at the start.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: A module MUST be able to offer named services, each with its own implementation. The name begins with the name of the module.
- **FR-002**: Another module MUST be able to replace a service, without a change to its owner or to those who use it.
- **FR-003**: Everybody who uses a service MUST get the same implementation, in commands and while reading. It MUST NOT depend on the order of the modules.
- **FR-004**: More than one replacement for a service MUST stop the start before any storage changes. The message MUST name the service and all modules that replace it.
- **FR-005**: A replacement for an unknown service or of another form, and two services with the same name, MUST stop the start in the same way.
- **FR-006**: Using a service that its owner did not list MUST fail.
- **FR-007**: An operator MUST be able to list all services, and which module replaces each. The start MUST write the replaced ones to the log.
- **FR-008**: What a service gets and gives back is a public contract. A service that ends MUST keep working for at least one more major version of the platform, and a replacement for it MUST cause a warning at the start.

### Key Entities

- **Service**: a named part of a module with a fixed form, that can be replaced as a whole.
- **Replacement**: another implementation of a service, from another module.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: In a test of every order of four sample modules, the implementation that answers is always the one in the list.
- **SC-002**: Getting a service takes less than 0.001 milliseconds.
- **SC-003**: A developer who follows the guide replaces a service with less than 25 lines of code.

## Assumptions

- Replacements are written in Rust and are part of the program, like modules. Changing one needs a new build.
- **One service has one implementation at a time.** Things that a shop has several of, such as delivery kinds or payment methods, are not replacements. Their owner collects them with a hook, or offers a list of its own.
- The owner always has its own implementation, so every shop works without replacements.
- A service is not limited in what it may do. Its owner says so in its contract, for example whether it may ask another company. The rules for commands count there too: no calls to other companies while a transaction is open.
- The platform does not check what a service answers. Whoever uses it must do that, as with every answer from outside.
- The framework offers no services of its own. This spec is tested with sample modules.
