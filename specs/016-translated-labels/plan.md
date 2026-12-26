# Implementation Plan: Translated labels

**Branch**: `016-translated-labels` | **Date**: 2026-12-26 | **Spec**: [spec.md](./spec.md)

**Status**: approved

## Summary

The module `catalog` gets three tables: translations of categories, translations of attributes with their choices, and
the word list for options. Products are not changed. Labels are looked up when they are read, so a translated word is
visible in all products at once.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: none that are new

**Storage**: PostgreSQL 18, three new tables in the schema `catalog`

**Testing**: `cargo test` with a real PostgreSQL

**Target Platform**: Linux server. macOS for development

**Project Type**: an extension of the module `modules/catalog`

**Performance Goals**: with 100,000 products, 50,000 words and 5 languages, 50 ms for one product, 200 ms for a page of a channel, 1 second for a page of missing translations

**Constraints**: no translation belongs to something that is gone, and no accepted change is lost, whatever callers do at the same moment

**Scale/Scope**: 50 languages. A test shop with 1,800,000 option values

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Pass | 3 stories, 10 requirements, one module |
| II. Modules own their data | Pass | All tables belong to the catalog. Other modules use `api.rs` |
| III. Local work is one transaction | Pass | All translations of a request and their change log entries are one transaction |
| IV. Exact money | Pass | No money |
| V. One path | Pass | The same commands for staff, apps and agents, with permissions that exist |
| VI. Tests prove the hard cases | Pass | Labels, choices, categories and languages are changed at the same time, on a real PostgreSQL |
| VII. Named extension points | Pass | No new ones, because the spec asks for none |
| VIII. Original code | Pass | Designed from the spec. No Magento option labels or Medusa code were used |

## Project Structure

### Documentation (this feature)

[research.md](./research.md), [data-model.md](./data-model.md), [contracts/http.md](./contracts/http.md) and
[quickstart.md](./quickstart.md).

### Source Code (repository root)

```text
modules/catalog/
├── migrations/0007_label.sql
├── src/
│   ├── label/
│   │   ├── mod.rs       # translations of labels, and which text a reader gets. No database
│   │   ├── store.rs     # translations of categories and attributes
│   │   └── word.rs      # the word list, and the words without a translation
│   ├── commands/label.rs     # translate a category, an attribute and words
│   ├── queries/label.rs      # translations, words, and what is missing
│   ├── queries.rs, queries/special.rs   # categories, attributes and products in a language
│   ├── attribute/store.rs    # a removed choice takes its translations with it
│   ├── language/store.rs, commands/language.rs   # labels keep a language in use
│   └── api.rs, endpoints.rs, lib.rs
└── tests/               # label, and more in race, http and speed
docs/guides/translate-labels.md      # new, for developers of clients
```

## Test Plan

| Spec item | Test |
|---|---|
| Story 1 | Translate a category and an attribute, read them in three languages, take them back. All problems together |
| Story 2 | One word in two products and in a new one. One word with two meanings. Other upper and lower case. A renamed value |
| Story 3 | Read the missing labels, translate exactly these, and read an empty list. Also in pages of 1 |
| Edge cases | One test for each |
| FR-006, SC-003 | 10 callers translate while choices are removed, and categories and languages go away |
| FR-007 | 10 callers translate the same label. Staff edit the text in the main language at the same time |
| FR-009 | A language is removed, or the main one changed, for each of the three kinds of translations |
| FR-010 | Each command with and without its permission |
| SC-001, SC-004 | Measured by hand in a large shop, and written in `research.md`. The list of missing words is also measured when nothing and when almost everything is translated |

## Complexity Tracking

No violations.
