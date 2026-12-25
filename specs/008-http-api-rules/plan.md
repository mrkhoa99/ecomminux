# Implementation Plan: HTTP API Rules

**Branch**: `008-http-api-rules` | **Date**: 2026-12-25 | **Spec**: [spec.md](./spec.md)

## Summary

A module lists its endpoints as data: a method, an address, and the command or read behind it. This part is in `kernel`
and knows nothing about HTTP. A new crate, `framework/http`, turns the list into a server and applies the rules: the
caller, retry keys, errors, versions and request IDs. A module therefore has no code for these rules and cannot get
them wrong.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: none that are new to the project. `http` uses axum, which `cli` already uses. `kernel` now uses
`humantime`, which `cli` already uses, because an endpoint must read and write times

**Storage**: no new tables. Retry keys, callers and entries are saved by F5, F6 and F7

**Testing**: `cargo test` with real HTTP requests and a real PostgreSQL, with connections that are cut and programs that are killed

**Target Platform**: Linux server. macOS for development

**Project Type**: a new library, `framework/http`, and a new part of `kernel`

**Performance Goals**: less than 1 ms for each command, without the network

**Constraints**: `kernel` stays free of HTTP code. Keys and visitor texts are never saved or logged

**Scale/Scope**: hundreds of endpoints. Bodies up to 1 MB. Pages of at most 100 records

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Pass | 3 stories, 10 requirements. Request limits (F20) and the API description (F21) are separate |
| II. Modules own their data | Pass | An endpoint runs the module's own command or read |
| III. Local work is one transaction | Pass | The body is read before the command starts, and the answer is sent after it ends |
| IV. Exact money | Pass | Amounts are sent as text |
| V. One path | Pass | Endpoints run the same commands, with the same check. Agent tools can use the same list later |
| VI. Tests prove the hard cases | Pass | Lost answers, killed programs and cut connections, over HTTP |
| VII. Named extension points | Pass | An old version of an endpoint stays beside the new one. See [contracts/http.md](./contracts/http.md) |
| VIII. Original code | Pass | Designed from the spec and public standards |

Checked again after the design: no violations.

## Project Structure

### Documentation (this feature)

```text
specs/008-http-api-rules/
├── spec.md
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/
│   ├── http.md          # what a client sees
│   └── endpoints.md     # what a module writes
└── tasks.md             # created next, by /speckit-tasks
```

### Source Code (repository root)

```text
framework/kernel/src/
├── api/
│   ├── mod.rs           # Endpoint, Method
│   ├── input.rs         # reads JSON and query text, and reports every wrong field
│   ├── output.rs        # writes JSON, with 64-bit numbers as text
│   ├── time.rs          # times as text in UTC
│   ├── page.rs          # Page, and the text that leads to the next one
│   └── audit.rs         # the endpoints of the audit record
├── audit/write.rs       # keeps the request ID in the log
├── command/database.rs  # a read waits only 5 seconds for a connection
└── module.rs            # Module::endpoints
framework/http/          # new
├── src/
│   ├── lib.rs           # checks the list and builds the router
│   ├── caller.rs        # access keys and visitors
│   ├── error.rs         # the one form of an error
│   └── request.rs       # request ID, limits and retry keys
└── tests/               # real requests, needs PostgreSQL
framework/cli/           # serves the router on the public address
examples/hello/          # an endpoint for a command and one for a list
tests/start/             # changes over HTTP while the program is killed
docs/guides/add-an-endpoint.md   # new, and small changes in other guides
```

**Structure Decision**: the list of endpoints is in `kernel`, because `Module` is there. HTTP itself is in
`framework/http`, as [Project structure](../../docs/guides/project-structure.md) planned.

## Test Plan

| Spec item | Test |
|---|---|
| Story 1, SC-001 | Every kind of wrong request to every endpoint of the sample: unknown address, wrong method, body that is not JSON, wrong type, too large, too slow, wrong fields, each kind of command error. One function checks the form of all answers |
| FR-001 | Two endpoints with the same address, and an unknown version, stop the start with code 2 and a message |
| FR-002 | An endpoint for a read without a permission does not compile |
| FR-004 | A mistake with a secret text in it: the answer has no details, and the log has the cause and the same request ID |
| Story 2, SC-003 | Every kind of caller with every sample permission, over HTTP and with the command |
| FR-005 | Unknown, expired and cancelled keys are refused, also at a public endpoint. A key in the address is ignored |
| FR-006 | Two visitors with the same retry key. A change without a visitor text is refused |
| FR-007, SC-002 | 1,000 changes with cut connections and killed programs, each sent again until it is answered |
| FR-008 | Follow the pages of the audit record while entries arrive. Same filters as the command line. A changed place, or one from other filters, is an input error |
| FR-009 | An endpoint with versions 1 and 2, one that did not change, and one that ended |
| Edge case: a client that leaves | Close the connection during a change. It is saved fully or not at all, and the next request works |
| FR-010 | Large IDs, amounts and times keep their exact value. Unknown fields are refused, also inside lists |
| SC-004 | Middle time of a command, direct and over HTTP, measured by hand and written in `research.md` |
| SC-005 | Search the log and a full database dump for keys and visitor texts |
| SC-006 | Follow the guide step by step in a copy, and count the lines |
| Stop | A request that has started is answered after the stop signal |

## Complexity Tracking

No violations. `kernel` gets its own code that reads JSON input, about 490 lines without tests. The first estimate was
150. It is needed because serde stops at the first wrong field. [research.md](./research.md) has the reasons.
