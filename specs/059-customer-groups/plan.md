# Implementation Plan: Customer groups

**Branch**: `059-customer-groups` | **Date**: 2026-12-28 | **Spec**: [spec.md](./spec.md)

**Status**: Accepted without separate approval. The maintainer asked for this

## Summary

The module `customer` gets a table of groups, and each account has one. A new shop starts with four groups, and new customers are in `general`.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: none new

**Storage**: PostgreSQL. A new table `customer.customer_group`, and a new column of `customer.account`

**Testing**: `cargo test` with a real PostgreSQL

**Target Platform**: Linux server. macOS for development

**Project Type**: an addition to the module `customer`

**Performance Goals**: a page of customers in less than 50 ms

**Constraints**: customers never see the group

**Scale/Scope**: millions of accounts, and a few groups

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Pass | 2 stories, 10 requirements, one module |
| II. Modules own their data | Pass | Others ask with `api::group_of` |
| III. Local work is one transaction | Pass | All customers of a command, or none |
| IV. Exact money | Pass | No money |
| V. One path | Pass | Every change is a command with a permission |
| VI. Tests prove the hard cases | Pass | Deleting a group while customers move into it |
| VII. Named extension points | Pass | None new. The change log has each change |
| VIII. Original code | Pass | Designed from the spec |

Checked again after the design: no violations.

## Project Structure

```text
specs/059-customer-groups/
modules/customer/migrations/0002_customer_group.sql
modules/customer/src/{api,group,lib,queries,store}.rs
modules/customer/tests/groups.rs
docs/guides/customer-groups.md
```
