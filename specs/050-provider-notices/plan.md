# Implementation Plan: Provider notices

**Branch**: `050-provider-notices` | **Date**: 2026-12-28 | **Spec**: [spec.md](./spec.md)

**Status**: Accepted without separate approval. The maintainer asked for this

## Summary

A notice is only a hint. The provider checks it and names the payments. The shop marks them, adds one job, and answers. The job asks the company as always.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: no new ones

**Storage**: PostgreSQL, two new columns in `payment`

**Testing**: `cargo test` with a real PostgreSQL, a worker, and a bank that sends wrong notices

**Target Platform**: Linux server. macOS for development

**Project Type**: the framework (`kernel`, `http`) and the module `payment`

**Performance Goals**: a notice is answered in less than 25 ms

**Constraints**: no network call before the answer. Nobody trusts a notice

**Scale/Scope**: millions of payments, several notices for each

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Pass | 3 stories, 8 requirements |
| II. Modules own their data | Pass | Only `payment` changes. Orders follow the change log, as before |
| III. Local work is one transaction | Pass | The mark and the job are saved together. The company is asked later |
| IV. Exact money | Pass | The amount comes from the question, and is compared as before |
| V. One path | Pass | A notice, a buyer and a job ask with the same function |
| VI. Tests prove the hard cases | Pass | The tests come from the spec. Random notices, many at once |
| VII. Named extension points | Pass | `Provider::notice` |
| VIII. Original code | Pass | Designed from the spec |

Checked again after the design: no violations.

## Project Structure

```text
specs/050-provider-notices/
framework/kernel/src/api/{mod,message}.rs   # an endpoint for messages of companies
framework/http/src/request.rs               # its rules: exact bytes, no caller, no retry key
framework/http/tests/messages.rs
modules/payment/migrations/0003_notices.sql
modules/payment/src/notice.rs               # the address, the mark and the job
modules/payment/src/{provider,settle,store,test_provider}.rs
modules/payment/tests/{notices,notices_random}.rs
modules/sales/tests/finish.rs               # an order that a notice finishes
docs/guides/{add-a-payment-provider,add-an-endpoint,take-payments}.md
```

## Complexity Tracking

A new kind of endpoint. The others need JSON and a retry key, which companies do not send, and they change the bytes that a signature is for.
