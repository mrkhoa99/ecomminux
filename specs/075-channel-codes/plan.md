# Implementation Plan: Channels by their code, and a default channel

**Branch**: `075-channel-codes` | **Date**: 2026-12-29 | **Spec**: [spec.md](./spec.md)

**Status**: Accepted without separate approval

## Summary

The module `catalog` gets a type for the code of a channel. Every input that names a channel uses it, and the two functions that find an open channel take it. Inside the database, IDs stay. A new shop gets a market, a channel and a language.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: none new

**Storage**: PostgreSQL. One column in `catalog.market`, and the first rows of a new shop

**Testing**: `cargo test` with a real PostgreSQL

**Target Platform**: Linux server. macOS for development

**Project Type**: a change of the module `catalog` and of all modules with a channel in their input

**Performance Goals**: at most 1 ms more for each request

**Constraints**: an existing shop does not change

**Scale/Scope**: 9 modules, about 25 inputs, and 23 test files that add a channel

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Pass | 3 stories, 8 requirements |
| II. Modules own their data | Pass | Only `catalog` turns a code into an ID |
| III. Local work is one transaction | Pass | The code is looked up in the transaction of the command |
| IV. Exact money | Pass | The currency can change only while nothing has a price in it |
| V. One path | Pass | One type and two functions for all modules |
| VI. Tests prove the hard cases | Planned | A code made of digits, wrong and closed channels, an upgrade of a shop with data, and a price that is saved while the currency changes |
| VII. Named extension points | Pass | Modules can refuse a new currency at the place `catalog.before_change_currency` |
| VIII. Original code | Pass | Nothing was looked at elsewhere |

## Project Structure

```text
specs/075-channel-codes/
modules/catalog/src/market/code.rs                 # the type
modules/catalog/src/shop/ask.rs                    # finds an open channel
modules/catalog/src/commands/market.rs             # the currency, and the default channel
modules/catalog/migrations/                        # the first rows
modules/{cart,checkout,customer,email,payment,pricing,sales,search}/src/
docs/guides/
```
