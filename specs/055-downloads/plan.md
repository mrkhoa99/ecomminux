# Implementation Plan: Downloadable products

**Branch**: `055-downloads` | **Date**: 2026-12-28 | **Spec**: [spec.md](./spec.md)

**Status**: Accepted without separate approval. The maintainer asked for this

## Summary

A new module `download` adds the delivery kind `download` to the catalog, and a private kind of file. A command starts a download: it takes held money, locks the order, compares the
limits and saves one row. This row lets the buyer read the file for 24 hours. Reading is not counted.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: no new ones

**Storage**: PostgreSQL, a new schema `download` with 5 tables. The bytes are in the file storage

**Testing**: `cargo test` with a real PostgreSQL and files in a folder

**Target Platform**: Linux server. macOS for development

**Project Type**: a new module

**Performance Goals**: 50 ms to start a download

**Constraints**: no network call inside a transaction

**Scale/Scope**: millions of downloads

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Pass | 3 stories, 10 requirements, one module |
| II. Modules own their data | Pass | `download` uses only `api.rs` of the others. They do not know it, and did not change |
| III. Local work is one transaction | Pass | The provider is asked before it |
| IV. Exact money | Pass | Only compares sums of refunds |
| V. One path | Pass | One command starts downloads |
| VI. Tests prove the hard cases | Pass | Many at once, and random actions of several people |
| VII. Named extension points | Pass | Uses `catalog.delivery_kinds`. None new |
| VIII. Original code | Pass | Designed from the spec |

Checked again after the design: no violations.

## Project Structure

```text
specs/055-downloads/
modules/download/migrations/0001_download.sql
modules/download/src/{api,lib,files,start,queries,store}.rs
modules/download/tests/{downloads,random,speed}.rs
modules/download/tests/support/mod.rs
shop/src/main.rs
docs/guides/sell-downloads.md
```
