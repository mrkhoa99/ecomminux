# Tasks: File storage

**Input**: Design documents from `specs/017-file-storage/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/

**Tests**: Required by the constitution, principle VI.

**Format**: `[ID] [P?] [Story] Description`. `[P]` means it can be done in parallel.

## Phase 1: Foundation

- [X] T001 Add the table with the rules for `File.key`, `File.name`, `File.state`, `File.size` and `File.uses` of `data-model.md` in `framework/kernel/migrations/kernel/0005_file.sql`
- [X] T002 Add the kinds and types of files in `framework/kernel/src/file/kind.rs`, `Module::file_kinds`, and the rules for them in `framework/kernel/src/registry.rs`, with unit tests
- [X] T003 Add `use_file`, `release_file` and the reads in `framework/kernel/src/file/mod.rs`, and the steps of sending and removing in `framework/kernel/src/file/steps.rs`
- [X] T004 Test uses, refusals, failed commands, and a command and a clean-up at the same moment in `framework/kernel/tests/file.rs`

## Phase 2: User Story 1 - Send a file and show it (P1)

**Goal**: a sent file is used and read. **Independent Test**: send a photo, use it, and read it without a key.

- [X] T005 [US1] Add the folder in `framework/files/src/folder.rs`, and sending, reading and the clean-up in `framework/files/src/lib.rs`
- [X] T006 [US1] Serve the addresses of `contracts/http.md`, with parts of a file and safe headers, in `framework/http/src/file.rs`
- [X] T007 [US1] Test sizes, types, names, broken uploads, parts and the clean-up, and 50 harmful files for SC-005, in `framework/files/tests/`

## Phase 3: User Story 2 - Keep a file private (P1)

**Goal**: only allowed callers read a private file. **Independent Test**: three callers ask for the same file.

- [X] T008 [US2] Ask the module before a private file is read, in `framework/files/src/lib.rs` and `framework/http/src/file.rs`
- [X] T009 [US2] Test allowed, not allowed, no caller, and a permission that is taken away, in `framework/files/tests/`

## Phase 4: User Story 3 - Choose where files are kept (P2)

**Goal**: the same with S3, and a move without new addresses. **Independent Test**: all tests with both kinds of storage.

- [X] T010 [US3] Add S3 in `framework/files/src/s3.rs`, and run every test with it
- [X] T011 [US3] Add the settings, the check at the start, and `ecomminux files clean | check | copy` in `framework/cli/src/`
- [X] T012 [US3] Test the start with a wrong storage, the three commands, and a program that is killed at random (SC-002) in `tests/start/tests/files.rs`
- [X] T013 [US3] Start RustFS in `.github/workflows/ci.yml` and `compose.yaml`

## Phase 5: Finish

- [X] T014 Add a photo and a private document to `examples/hello/src/people.rs`, with a test
- [X] T015 [P] Write `docs/guides/store-files.md`, and update the other guides and `README.md`
- [X] T016 Run every step of `quickstart.md` and of the guide, measure SC-001 and SC-004, and write the results in `research.md`
- [X] T017 Break the code on purpose in the riskiest places and check that a test fails each time
- [X] T018 Compare the code with the spec, and update the status in `specs/README.md`

## Order

The foundation, then story 1, story 2, and story 3.
