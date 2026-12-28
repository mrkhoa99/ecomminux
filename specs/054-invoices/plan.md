# Implementation Plan: Invoices and credit notes

**Branch**: `054-invoices` | **Date**: 2026-12-28 | **Spec**: [spec.md](./spec.md)

**Status**: Accepted without separate approval. The maintainer asked for this

## Summary

A new module `invoicing` follows orders and refunds in the change log. For each changed order, one command compares what should be there with what is there, and writes the
missing documents. The numbers come from a row that is counted up in the same transaction.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: no new ones

**Storage**: PostgreSQL, a new schema `invoicing` with 4 tables. Triggers refuse changes of documents

**Testing**: `cargo test` with a real PostgreSQL and a worker

**Target Platform**: Linux server. macOS for development

**Project Type**: a new module, and small additions to `checkout`, `sales` and `payment`

**Performance Goals**: 100 invoices in a second

**Constraints**: no number without a document

**Scale/Scope**: millions of documents

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Exception | 3 stories, 10 requirements. Three modules get small additions, see below |
| II. Modules own their data | Pass | `invoicing` uses only `api.rs` of the others. They do not know it |
| III. Local work is one transaction | Pass | The number, the document and the place in the change log together. No network |
| IV. Exact money | Pass | `Amount::split_by`, and the rest is what is left |
| V. One path | Pass | Staff, followers and jobs use the same command |
| VI. Tests prove the hard cases | Pass | Many at once, stopped attempts, random events |
| VII. Named extension points | Pass | None new. Other modules follow `invoicing.document` |
| VIII. Original code | Pass | Designed from the spec |

Checked again after the design: no other violations.

## Project Structure

```text
specs/054-invoices/
modules/invoicing/migrations/0001_document.sql
modules/invoicing/src/{api,lib,write,credit,seller,queries,store}.rs
modules/invoicing/tests/{documents,random,speed}.rs
modules/checkout/src/record.rs          # the tax rate of each line
modules/sales/src/{api,store}.rs        # order_now, line_rates, orders_of_payments
modules/payment/src/{api,store}.rs      # refunds, payments_of_moves
shop/src/main.rs
docs/guides/send-invoices.md
```

## Complexity Tracking

| Exception | Why | Simpler way that was refused |
|---|---|---|
| Additions to `checkout`, `sales` and `payment` | They are only entry points for the new module | Reading their tables, which principle II forbids |
