# Implementation Plan: Module Setup

**Branch**: `001-module-setup` | **Date**: 2026-12-24 | **Spec**: [spec.md](./spec.md)

## Summary

A project lists its modules in `main.rs`. At start, the platform checks the list, sorts it by
dependency, and applies each module's storage changes in that module's own PostgreSQL schema. It then
runs as `server`, `worker` or `all`. A small operator address reports what is ready.

We use sqlx's own migration runner, with one history table per module. We do not write a runner.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94 (required by sqlx 0.9.1)

**Primary Dependencies**: tokio 1.55, sqlx 0.9.1 (`postgres`, `migrate`, `macros`), axum 0.8.9, clap 4.6, serde 1, thiserror 2, tracing 0.1, tracing-subscriber 0.3

**Storage**: PostgreSQL 18. Older versions are not tested yet, so they are not promised

**Testing**: `cargo test` on a real PostgreSQL. `#[sqlx::test]` gives each test a fresh database

**Target Platform**: Linux server. macOS for development

**Project Type**: library plus command-line program

**Performance Goals**: none beyond the spec. A restart with nothing to apply should feel instant

**Constraints**: no service other than PostgreSQL. No storage change before the module list is valid

**Scale/Scope**: about 10 to 30 modules, and up to 5 copies starting together

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Pass | 3 stories, 10 requirements. Only what the spec asks for is planned |
| II. Modules own their data | Pass | One schema per module. Not yet enforced by database permissions, see research item 8 |
| III. Local work is one transaction | Pass | Each storage change and its history row commit together |
| IV. Exact money | Not used | |
| V. One path | Pass | The operator address is read-only |
| VI. Tests prove the hard cases | Pass | Concurrent starts and killed starts are tested on PostgreSQL |
| VII. Named extension points | Pass | `Module` is the first public contract, see [contracts/module.md](./contracts/module.md) |
| VIII. Original code | Pass | |

Checked again after the design: no violations.

## Project Structure

### Documentation (this feature)

```text
specs/001-module-setup/
├── spec.md
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/
│   ├── module.md        # what a module author writes
│   └── operator.md      # command, settings, addresses, exit codes
└── tasks.md             # created next, by /speckit-tasks
```

### Source Code (repository root)

```text
Cargo.toml                     # workspace, shared dependency versions
compose.yaml                   # PostgreSQL 18, and the program built from the Dockerfile
Dockerfile                     # image of the program, added on request during the build
framework/
├── kernel/
│   ├── src/
│   │   ├── module.rs          # Module trait
│   │   ├── registry.rs        # name checks, dependency order
│   │   ├── setup.rs           # apply storage changes
│   │   └── status.rs          # state of each module
│   └── tests/setup.rs         # needs PostgreSQL
└── cli/
    └── src/
        ├── lib.rs             # run(modules), called by every project
        ├── config.rs          # flags and environment
        ├── ops.rs             # operator address
        └── main.rs            # the default project, with an empty list for now
examples/
└── hello/                     # sample project with two small modules
tests/
└── start/                     # test project, and tests that start it as a real program
docs/guides/add-a-module.md
.github/workflows/ci.yml       # format, lint, tests
```

**Structure Decision**: two crates. `kernel` has no HTTP or command-line code, so a module depends only
on `kernel`. `cli` is a library as well as a program, so a developer's project calls the same
`run(modules)`.

## Test Plan

| Spec item | Test |
|---|---|
| Story 1 | Fresh start, second start, and a list in the wrong order |
| Story 2 | Missing module, cycle, same name twice, edited change, failing change |
| Story 3 | Each role starts the program and reads its status |
| SC-002 | 100 rounds of 5 concurrent setups, plus 10 rounds of 5 real processes |
| FR-006 | Kill the program during a slow storage change, start again, check the result |
| FR-008 | Remove a module from the list and check that its data stays |
| Database unavailable | Start without a database, and stop the database while running |

SC-001 (a sample module in under 15 minutes) needs a person to try it. It cannot be a test.

## Complexity Tracking

No violations.
