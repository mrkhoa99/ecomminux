# Tasks: Load images

**Input**: Design documents from `specs/023-load-images/`

**Tests**: Required by the constitution, principle VI.

## Phase 1: Foundation

- [x] T001 Let jobs fetch files, in `framework/kernel/src/file/work.rs` and `framework/kernel/src/job/mod.rs` (FR-009)
- [x] T002 Fetch safely in `framework/files/src/fetch.rs`, with tests for every range and way to hide it (FR-007, FR-010, SC-003)
- [x] T003 Add `ECOMMINUX_FETCH_FROM` in `framework/cli/src/config.rs` (FR-008)
- [x] T004 Add the table of `data-model.md` in `modules/catalog/migrations/0012_loaded_image.sql`

## Phase 2: User Story 1 - Bring photos with a file (P1)

- [x] T005 [US1] Read and check `images` in `modules/catalog/src/load/images.rs` (FR-001)
- [x] T006 [US1] Add the job, and connect images in the order of the line, in `modules/catalog/src/load/images.rs` (FR-002)
- [x] T007 [US1] Test it in `modules/catalog/tests/load_images.rs`, and with killed workers in `tests/start/tests/copies.rs` (SC-002)

## Phase 3: User Story 2 - Load the file again (P1)

- [x] T008 [US2] Remove old images, and find the same bytes, in `modules/catalog/src/load/images.rs` (FR-003, FR-004)
- [x] T009 [US2] Pass over unchanged lines in `modules/catalog/src/load/store.rs` (FR-005), and test it in `modules/catalog/tests/load_images.rs`

## Phase 4: User Story 3 - Fetch safely, and see what is missing (P1)

- [x] T010 [US3] List missing images in `modules/catalog/src/queries/image.rs` (FR-006), and test it in `modules/catalog/tests/load_images.rs`

## Phase 5: Polish

- [x] T011 Measure SC-001 in `modules/catalog/tests/load_images.rs`, and write the results in `specs/023-load-images/research.md`
- [x] T012 Update `docs/guides/load-products.md` and `docs/guides/work-in-the-background.md`, and run the requests
- [x] T013 Break the code on purpose, and add tests for what is not noticed
- [x] T014 Compare everything with the spec, and update `specs/README.md`
