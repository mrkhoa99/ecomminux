# Tasks: Image sizes

**Input**: Design documents from `specs/021-image-sizes/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/

**Tests**: Required by the constitution, principle VI.

**Format**: `[ID] [P?] [Story] Description`. `[P]` means it can be done in parallel.

## Phase 1: Foundation

- [x] T001 Add `File.copy_of` of `data-model.md` in `framework/kernel/migrations/kernel/0008_file_copy.sql`
- [x] T002 Connect, read and release copies in `framework/kernel/src/file/copies.rs` and `steps.rs` (FR-006, FR-009)

## Phase 2: User Story 1 - Load a small image (P1)

**Goal**: products show copies that look like the original. **Independent Test**: images of all types.

- [x] T003 [P] [US1] Make copies from bytes in `framework/files/src/resize.rs` (FR-001, FR-002, FR-003, FR-008), with test images in `framework/files/tests/images/`
- [x] T004 [US1] Read the original and send the copies in `framework/files/src/copies.rs`
- [x] T005 [US1] Show `copies` in `modules/catalog/src/queries/image.rs` (FR-004)

## Phase 3: User Story 2 - Staff do not wait (P1)

**Goal**: copies come from a job. **Independent Test**: products before, during and after the work.

- [x] T006 [US2] Add `Work::make_copies` in `framework/kernel/src/job/mod.rs`, and `Worker::with_files` in `framework/worker/src/lib.rs` and `framework/cli/src/lib.rs`
- [x] T007 [US2] Add the follower and the job in `modules/catalog/src/image/copies.rs`, with `Image.copies_asked` of `data-model.md` in `modules/catalog/migrations/0010_image_copies.sql` (FR-005, FR-006)
- [x] T008 [US2] Test it in `modules/catalog/tests/copies.rs`

## Phase 4: User Story 3 - Existing images get copies (P2)

**Goal**: an upgraded shop gets all copies. **Independent Test**: images without copies in the table.

- [x] T009 [US3] Build the follower with jobs of their own kind in `modules/catalog/src/image/copies.rs` (FR-007), and test it in `modules/catalog/tests/copies.rs`

## Phase 5: Polish

- [x] T010 Kill workers while images change (SC-003), in `tests/start/tests/copies.rs`
- [x] T011 Measure SC-001, SC-002 and SC-004, and write the results in `specs/021-image-sizes/research.md`
- [x] T012 Update `docs/guides/product-images.md`, and compare copies with their originals by eye
- [x] T013 Upgrade a shop from the version before
- [x] T014 Break the code on purpose, and add tests for what is not noticed
- [x] T015 Compare everything with the spec, and update `specs/README.md`

## Dependencies

Phase 1 comes first. US1 can be tested without a worker. US2 needs US1, and US3 needs US2.
