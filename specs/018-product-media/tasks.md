# Tasks: Product media

**Input**: Design documents from `specs/018-product-media/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/

**Tests**: Required by the constitution, principle VI.

**Format**: `[ID] [P?] [Story] Description`. `[P]` means it can be done in parallel.

## Phase 1: Foundation

- [X] T001 Save `File.width` and `File.height` of `data-model.md` in `framework/kernel/migrations/kernel/0006_image_size.sql` and `framework/kernel/src/file/`
- [X] T002 Measure an image while it is sent (FR-002) in `framework/files/src/image.rs`, and test it with real images in `framework/files/tests/images/`
- [X] T003 Add the storage in `modules/catalog/migrations/0008_image.sql`, with the rules of `data-model.md`

## Phase 2: User Story 1 - Give a product its images (P1)

**Goal**: a product shows its images in the chosen order. **Independent Test**: works without links and texts.

- [X] T004 [US1] Add the rules of the list in `modules/catalog/src/image/mod.rs`, with the limits of `ProductImage.file_id` and `ProductImage.place` in `data-model.md`, and load and save it in `modules/catalog/src/image/store.rs`
- [X] T005 [US1] Add `SetImages` in `modules/catalog/src/commands/image.rs`, and the kind of file in `modules/catalog/src/lib.rs`
- [X] T006 [US1] Show images in a product, and the main image in lists, in `modules/catalog/src/queries.rs`, `modules/catalog/src/queries/market.rs` and `modules/catalog/src/queries/image.rs`
- [X] T007 [US1] Test it in `modules/catalog/tests/image.rs`

## Phase 3: User Story 2 - Show the right image for a variant (P1)

**Goal**: each variant has the right images. **Independent Test**: the table of the spec.

- [X] T008 [US2] Save links with the rules of `ImageLink.value_id` in `data-model.md`, and choose the images of a variant in `modules/catalog/src/image/`
- [X] T009 [US2] Refuse to remove a value with an image in `modules/catalog/src/commands/edit.rs` (FR-007)
- [X] T010 [US2] Test it in `modules/catalog/tests/image.rs`

## Phase 4: User Story 3 - Describe images in words (P2)

**Goal**: texts in the language of the reader. **Independent Test**: two languages, read in three.

- [X] T011 [US3] Save texts with the limits of `ProductImage.text` and `ImageText.text` in `data-model.md`, and give them to readers in `modules/catalog/src/queries/special.rs`
- [X] T012 [US3] Keep a language in use in `modules/catalog/src/commands/language.rs`, and list products without a text in `modules/catalog/src/queries.rs` (FR-008)
- [X] T013 [US3] Test it in `modules/catalog/tests/image.rs`

## Phase 5: Finish

- [X] T014 Test images, option values, languages and the clean-up of files at the same time in `modules/catalog/tests/race.rs`, and permissions in `modules/catalog/tests/http.rs`
- [X] T015 [P] Write `docs/guides/product-images.md`, and update `README.md`
- [X] T016 Run every step of `quickstart.md`, measure SC-001 and SC-004 in `modules/catalog/tests/speed.rs`, and write the results in `research.md`
- [X] T017 Break the code on purpose in the riskiest places and check that a test fails each time
- [X] T018 Compare the code with the spec, and update the status in `specs/README.md`

## Order

The foundation, then the stories in order.
