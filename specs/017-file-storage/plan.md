# Implementation Plan: File storage

**Branch**: `017-file-storage` | **Date**: 2026-12-26 | **Spec**: [spec.md](./spec.md)

## Summary

PostgreSQL knows every file, and the storage has only the bytes. A row is saved **before** the first byte is sent, and
removed **after** the bytes are gone. So a crash can leave bytes that nobody uses, but never bytes that nobody knows.
The clean-up only needs to read the table.

A module lists its kinds of files. It gets an address for sending without more code. In a command, it calls
`tx.use_file` and `tx.release_file`, which are saved with the rest of the command.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: `object_store` 0.14 for the S3 rules, with `reqwest` and `rustls` for HTTPS. See
[research.md](./research.md), section 3

**Storage**: one new table, `kernel.file`. The bytes are in a folder or in S3-compatible storage

**Testing**: `cargo test` with a real PostgreSQL, a folder, and RustFS (an open-source S3 server) in Docker

**Target Platform**: Linux server. macOS for development

**Project Type**: a new framework crate `files`, and parts in `kernel`, `http` and `cli`

**Performance Goals**: less than 200 MB of memory for 20 uploads of 100 MB at the same time

**Constraints**: no contact with the storage while a transaction is open. A used file is never removed

**Scale/Scope**: millions of files, up to 1 GB each

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Pass | 3 stories, 10 requirements. Images and their sizes are C6 |
| II. Modules own their data | Pass | A module can use only its own kinds. It keeps the ID of the file in its own table |
| III. Local work is one transaction | Pass | Bytes are sent and removed between transactions. After a crash at any point, the clean-up can finish |
| IV. Exact money | Pass | No money |
| V. One path | Pass | The same address and permission for people, apps and agents |
| VI. Tests prove the hard cases | Pass | Callers, clean-ups and a killed program at the same time. See the test plan |
| VII. Named extension points | Pass | Kinds are listed by the module. Replacing the storage by a module is F12 |
| VIII. Original code | Pass | Designed from the spec |

PostgreSQL stays the only required service, because a folder is enough.

Checked again after the design: no violations.

## Project Structure

### Documentation (this feature)

```text
specs/017-file-storage/
├── spec.md
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/files.md   # for module developers and operators
├── contracts/http.md    # for clients
└── tasks.md             # created next, by /speckit-tasks
```

### Source Code (repository root)

```text
framework/kernel/
├── migrations/kernel/0005_file.sql
├── src/file/            # FileKind, FileType, Accept, the table, use and release
├── src/module.rs        # Module::file_kinds
└── tests/file.rs
framework/files/         # new crate: the folder, S3, sending, reading, clean-up, check and copy
├── src/
└── tests/               # each test runs with both kinds of storage
framework/http/          # the addresses for sending and reading
framework/cli/           # settings, the check at the start, and `ecomminux files clean | check | copy`
examples/hello/          # `people` gets a public photo and a private document
tests/start/             # starts with a storage that works, is missing, or cannot be written to
.github/workflows/       # starts RustFS for the tests
docs/guides/store-files.md       # new, and small changes in other guides
```

## Test Plan

| Spec item | Test |
|---|---|
| Story 1 | Send, use and read the same bytes. Too large with and without a stated length, empty, wrong type, no permission. A failed command, then the same file again. The clean-up after a day |
| Story 2 | Allowed, not allowed, no caller, and a permission that is taken away. The refusal is equal to an unknown file, byte by byte except the request ID |
| Story 3 | All tests of stories 1 and 2 with both kinds of storage. Copy while files are sent. A missing and a damaged file. Starts with a wrong storage: no password in the message |
| FR-003 | A file of another module, of another caller, and one that is still being sent |
| FR-005, edge case | A command and a clean-up for the same file at the same moment, many times |
| SC-001 | Follow the guide in a copy, and count the lines |
| SC-002 | 10 callers with 1,000 files, clean-ups, and a program that is killed at random |
| SC-004 | Measured by hand with both kinds of storage, and written in `research.md` |
| SC-005 | 50 harmful files. Checked by the headers of the answer, and some of them in a real browser |

A test cannot wait for a day, so tests move the time in the table back.

## Complexity Tracking

No violations. The new dependency brings about 30 crates that the project does not have yet. The reason is in
[research.md](./research.md), section 3.
