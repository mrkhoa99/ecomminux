# Tasks: HTTP API Rules

**Input**: Design documents from `specs/008-http-api-rules/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/

**Tests**: Required by the constitution, principle VI.

**Format**: `[ID] [P?] [Story] Description`. `[P]` means it can be done in parallel.

## Phase 1: Setup

- [X] T001 Create the crate in `framework/http/Cargo.toml`, and add it to `Cargo.toml` and `framework/cli/Cargo.toml`

## Phase 2: User Story 1 - Get the same answers everywhere (P1)

**Goal**: a module lists its endpoints, and all of them answer in the same form.

**Independent Test**: send wrong requests of every kind to the endpoints of two modules, and compare the answers.

- [X] T002 [P] [US1] Read input and report every wrong field in `framework/kernel/src/api/input.rs`, with unit tests
- [X] T003 [P] [US1] Write 64-bit numbers as text in `framework/kernel/src/api/output.rs`, and times in `framework/kernel/src/api/time.rs`, with unit tests
- [X] T004 [US1] Add `Endpoint` with the rules of `data-model.md` in `framework/kernel/src/api/mod.rs`, and `Module::endpoints` in `framework/kernel/src/module.rs`
- [X] T005 [US1] Check the list and build the router in `framework/http/src/lib.rs`
- [X] T006 [US1] Add the one form of an error in `framework/http/src/error.rs`, with every code of `data-model.md`
- [X] T007 [US1] Add request IDs, limits, and a log line for each request in `framework/http/src/request.rs`, and keep the ID in `framework/kernel/src/audit/write.rs`
- [X] T008 [US1] Serve the router on the public address in `framework/cli/src/lib.rs`, and stop with code 2 for a wrong list
- [X] T009 [US1] Test every kind of wrong request, mistakes inside the platform and wrong lists in `framework/http/tests/rules.rs`

## Phase 3: User Story 2 - Call safely as an app, agent or visitor (P1)

**Goal**: every request has the right caller, and a change that is sent twice has one effect.

**Independent Test**: send requests with good, wrong, cancelled and missing keys, and send changes more than once.

- [X] T010 [US2] Find the caller from an access key or a visitor text in `framework/http/src/caller.rs`
- [X] T011 [US2] Require a retry key for changes, and say whether it is a repeat, in `framework/http/src/request.rs`
- [X] T012 [US2] Test every kind of caller with every sample permission, bad keys, visitors and repeats in `framework/http/tests/callers.rs`
- [X] T013 [US2] Search the log and the database for keys and visitor texts in `framework/http/tests/secrets.rs`
- [X] T014 [US2] Test 1,000 changes over HTTP while programs are killed, and a stop during a request, in `tests/start/tests/http.rs`

## Phase 4: User Story 3 - Read lists, and keep working after an upgrade (P2)

**Goal**: lists come in pages, and an old version keeps working.

**Independent Test**: read a long list while it grows, and call an old and a new version of the same endpoint.

- [X] T015 [US3] Add pages in `framework/kernel/src/api/page.rs`, with unit tests
- [X] T016 [US3] Add the endpoints of the audit record in `framework/kernel/src/api/audit.rs`
- [X] T017 [US3] Add versions and the notice for an old one in `framework/http/src/lib.rs`, with unit tests
- [X] T018 [US3] Test pages while entries arrive, every filter, and changed places in `framework/http/tests/lists.rs`

## Phase 5: Finish

- [X] T019 Add endpoints to `examples/hello/src/people.rs`, with a test over HTTP
- [X] T020 [P] Write `docs/guides/add-an-endpoint.md`, and update the other guides and `README.md`
- [X] T021 Run every step of `specs/008-http-api-rules/quickstart.md` and of the new guide, measure SC-004, and write the results in `specs/008-http-api-rules/research.md`
- [X] T022 Break the code on purpose in the riskiest places and check that a test fails each time
- [X] T023 Compare the code with the spec, and update the status in `specs/README.md`

## Order

Setup, then story 1. Stories 2 and 3 need the router from story 1, but not each other. Story 1 alone can already serve
public reads.
