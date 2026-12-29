# Implementation Plan: Addresses for staff

**Branch**: `076-staff-addresses` | **Date**: 2026-12-29 | **Spec**: [spec.md](./spec.md)

**Status**: Accepted without separate approval

## Summary

The crate `http` joins the version, the module and the address of an endpoint in one place. There it adds `admin` if the endpoint needs a permission. Nothing else decides about it.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: none new

**Storage**: no change

**Testing**: `cargo test` with a real PostgreSQL

**Target Platform**: Linux server. macOS for development

**Project Type**: a change of the framework crate `http`, and of tests and guides

**Performance Goals**: none. The router has as many addresses as before

**Constraints**: the permission is checked as before

**Scale/Scope**: about 200 endpoints, 43 test files and 40 guides

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Pass | 3 stories, 8 requirements |
| II. Modules own their data | Pass | No data |
| III. Local work is one transaction | Pass | No change |
| IV. Exact money | Pass | No amounts |
| V. One path | Pass | The address follows from the permission, and there is no second way |
| VI. Tests prove the hard cases | Planned | A purchase without `/v1/admin`, and the list of public requests |
| VII. Named extension points | Pass | A module of anybody gets the same rule |
| VIII. Original code | Pass | Nothing was looked at elsewhere |

## Project Structure

```text
specs/076-staff-addresses/
framework/http/src/lib.rs           # joins the address
framework/http/src/file.rs          # uploads
framework/kernel/src/registry.rs    # refuses a module with the name `admin`
tests/start/public_requests.txt     # all requests without a permission
docs/guides/open-to-the-internet.md
```
