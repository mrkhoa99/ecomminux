# Tasks: Translated labels

**Input**: Design documents from `specs/016-translated-labels/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/

**Tests**: Required by the constitution, principle VI.

**Format**: `[ID] [P?] [Story] Description`. `[P]` means it can be done in parallel.

## Phase 1: Foundation

- [X] T001 Add the storage in `modules/catalog/migrations/0007_label.sql`, with the rules of `data-model.md`
- [X] T002 Keep a language in use while labels are translated (FR-009), in `modules/catalog/src/commands/language.rs` and `modules/catalog/src/label/store.rs`

## Phase 2: User Story 1 - Translate attributes and categories (P1)

**Goal**: categories and attributes in the language of the reader. **Independent Test**: works without the word list.

- [X] T003 [US1] Load, save and apply translations in `modules/catalog/src/label/`
- [X] T004 [US1] Add `TranslateCategory` and `TranslateAttribute` in `modules/catalog/src/commands/label.rs`, with the limits of `CategoryLabel.name`, `CategoryLabel.description`, `AttributeLabel.name` and `AttributeLabel.choices` in `data-model.md`
- [X] T005 [US1] Take the translations of a removed choice away in `modules/catalog/src/commands/attribute.rs`
- [X] T006 [US1] Read categories and attributes in a language in `modules/catalog/src/queries.rs`, and their translations in `modules/catalog/src/queries/label.rs`
- [X] T007 [US1] Test it in `modules/catalog/tests/label.rs`

## Phase 3: User Story 2 - Translate options for all products (P1)

**Goal**: one translation for all products. **Independent Test**: two products and a new one with the same words.

- [X] T008 [US2] Load and save words in `modules/catalog/src/label/word.rs`, and add `TranslateWords` in `modules/catalog/src/commands/label.rs`, with the limits of `Word.option`, `Word.value` and `Word.text` in `data-model.md`
- [X] T009 [US2] Give options and labels to readers of a product in `modules/catalog/src/special/store.rs` and `modules/catalog/src/queries/special.rs`, and list words in `modules/catalog/src/queries/label.rs`
- [X] T010 [US2] Test it in `modules/catalog/tests/label.rs`

## Phase 4: User Story 3 - Find what is not translated (P2)

**Goal**: a list that is empty when the work is done. **Independent Test**: translate exactly what the list names.

- [X] T011 [US3] List labels without a translation in `modules/catalog/src/label/word.rs`, `modules/catalog/src/label/store.rs` and `modules/catalog/src/queries/label.rs`
- [X] T012 [US3] Test it in `modules/catalog/tests/label.rs`

## Phase 5: Finish

- [X] T013 Test labels, choices, categories and languages at the same time in `modules/catalog/tests/race.rs`, and permissions in `modules/catalog/tests/http.rs`
- [X] T014 [P] Write `docs/guides/translate-labels.md`, and update `README.md`
- [X] T015 Run every step of `quickstart.md`, measure SC-001 and SC-004 in `modules/catalog/tests/speed.rs`, and write the results in `research.md`
- [X] T016 Break the code on purpose in the riskiest places and check that a test fails each time
- [X] T017 Compare the code with the spec, and update the status in `specs/README.md`

## Order

The foundation, then the stories in order.
