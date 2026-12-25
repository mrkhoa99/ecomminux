# Feature Specification: Hooks

**Feature Branch**: `009-hooks`

**Created**: 2026-12-25

**Status**: Approved

**Map code**: F11. **Needs**: F3 (commands)

**Input**: User description: "A module adds a check or adjustment at a named place, in a clear order."

## User Scenarios & Testing *(mandatory)*

A shop often needs a small rule of its own: "a product needs a barcode before it is sold", or "wholesale customers
pay by weight". Today, a developer would have to edit the module that owns the product or the price, and repeat that
edit after every upgrade.

With this spec, a module can offer a **place** where other modules join in, such as "before a product is saved". What
another module adds there is a **hook**. There are two kinds of place:

- A **check** can refuse, with a reason. It changes nothing.
- An **adjustment** gets a value, such as a price, and gives back a new one.

The users of this spec are module developers, and operators who want to know what runs in their shop.

### User Story 1 - Add a check without editing the other module (Priority: P1)

A developer writes a module that refuses a product without a barcode. The catalog module is not changed.

**Why this priority**: extra checks are the most common reason to change somebody else's code.

**Independent Test**: add a sample module with a check to a sample project, and run the command with good and bad input.

**Acceptance Scenarios**:

1. **Given** a module that offers a check place, **When** another module adds a hook there, **Then** the hook runs each time, and the first module is not changed.
2. **Given** a hook that refuses, **When** the command runs, **Then** nothing is saved, and the caller gets the reason in the same form as for other wrong input.
3. **Given** three hooks at one place, two of which refuse, **When** the command runs, **Then** the caller gets both reasons at once.
4. **Given** a place without hooks, **When** the command runs, **Then** it works as before.

---

### User Story 2 - Adjust a value in a clear order (Priority: P1)

One module gives wholesale customers 10% off. Another rounds prices to 5 cents. The result depends on which one runs
first, so the shop must decide, and must always get the same answer.

**Why this priority**: price calculation (P3) needs it, and an unclear order gives wrong prices.

**Independent Test**: add two sample adjustments whose order matters, and compare the results for both orders.

**Acceptance Scenarios**:

1. **Given** two adjustments at one place, **When** the value is calculated, **Then** the second one gets the result of the first, and the order is the same every time and on every copy of the program.
2. **Given** the same project, **When** its developer changes the order of the modules in the project, **Then** the hooks run in the new order.
3. **Given** an adjustment that gives a value that is not allowed, such as a negative price, **When** the platform checks it with the rule of the place, **Then** the work fails, and the log names the place and the module that gave this value.

---

### User Story 3 - See what runs (Priority: P2)

A price looks wrong. The operator asks the platform which hooks run at which place, and finds the module.

**Why this priority**: hidden changes by other modules are the main complaint about plugin systems. The first two stories work without it.

**Independent Test**: ask for the list in a project with several hooks, and compare it with what really runs.

**Acceptance Scenarios**:

1. **Given** a project with hooks, **When** an operator asks for the list, **Then** it shows every place, its owner, its kind, and its hooks in the order in which they run. This also works without a database.
2. **Given** a hook that fails, **When** the operator looks at the log, **Then** it names the place and the module of the hook.
3. **Given** a hook at a place that will end, **When** the program starts, **Then** the hook still works, and a warning names the module, the place and what to use instead.

### Edge Cases

- A hook belongs to a place that no module in the project offers: the program does not start, and the message names the module and the place. A check that silently never runs is worse than no check.
- A module offers two places with the same name: the program does not start, and the message names the module and the place.
- One module adds two hooks at the same place: they run in the order in which the module lists them.
- A hook fails by mistake: the whole work fails, and nothing is saved. A hook is never skipped, because a skipped check could let a forbidden change through.
- A hook is slow: its time counts for the time limit of the command.
- A command is tried again after a conflict: its hooks run again, with fresh data.
- A request is repeated with the same retry key (F5): the saved answer is given, and no hook runs again.
- A command runs inside another one: the hooks of both run, each at its own place.
- A hook tries to change shop data: it is refused.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: A module MUST be able to offer named places, each of one kind: check or adjustment. The name begins with the name of the module. No other part of the module can be changed from outside.
- **FR-002**: A module MUST be able to add hooks at the places of other modules, without a change to those modules.
- **FR-003**: All checks at a place MUST run, and the caller MUST get the reasons of all that refuse. If one refuses, nothing MUST be saved.
- **FR-004**: Each adjustment MUST get the result of the one before. The owner of the place MUST be able to give a rule for the value, which is checked after each adjustment.
- **FR-005**: Hooks MUST run in the order of the modules in the project, except that a module always comes after the modules that it needs. The order MUST NOT depend on anything else.
- **FR-006**: A hook MUST NOT change shop data or contact an outside service. A check may read shop data. An adjustment MUST get only what the place gives to it, so that the same input always gives the same result.
- **FR-007**: A hook that fails by mistake MUST stop the work, and MUST NOT be skipped. The log MUST name the place and the module. The caller MUST NOT see details.
- **FR-008**: A hook at an unknown place, or two places with the same name, MUST stop the start before any storage changes.
- **FR-009**: An operator MUST be able to list all places and their hooks, in the order in which they run.
- **FR-010**: What a hook gets and gives back is a public contract. A place that is replaced MUST keep working for at least one more major version of the platform, and its hooks MUST cause a warning at the start.

### Key Entities

- **Place**: a named point in a module where others can join in. It has an owner, a kind, and a fixed form of what hooks get and give back.
- **Hook**: the code that a module adds at a place.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: In a test of every order of four sample modules, the hooks always run in the order that the list shows.
- **SC-002**: In 1,000 commands with a hook that refuses or fails at random, no refused or failed change is saved, and none is saved without all of its checks.
- **SC-003**: A place without hooks adds less than 0.01 milliseconds, and ten hooks less than 0.1 milliseconds, without the time of their own work.
- **SC-004**: A developer who follows the guide adds a check to another module with less than 20 lines of code.

## Assumptions

- Hooks are written in Rust and are part of the program, like modules. Adding one needs a new build. Plugins from others, which run in a closed box, are a later spec.
- **To react after a change, use the change log (F4), not a hook.** This is why hooks cannot change data. It also keeps the audit record clear: only commands change something.
- Replacing a whole service, such as the tax calculation, is F12.
- Switching a hook on and off, or changing the order, without a new build is not included. F13 (settings) can add it if a real shop needs it.
- The framework offers no places of its own. The first real ones come with products (C1) and price calculation (P3). This spec is tested with sample modules.
- A refusal is recorded in the audit record like other wrong input. The record does not name the module, but the log does.
