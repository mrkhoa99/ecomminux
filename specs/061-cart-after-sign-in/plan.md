# Implementation Plan: Guest cart after sign-in

**Branch**: `061-cart-after-sign-in` | **Date**: 2026-12-28 | **Spec**: [spec.md](./spec.md)

**Status**: Accepted without separate approval. The maintainer asked for this

## Summary

The module `customer` lets other modules run a function when a guest signs in, in the same transaction. `cart` moves the lines, and `checkout` the choices.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: none new. `cart` and `checkout` now name the module `customer`, which they already needed through `pricing`

**Storage**: PostgreSQL. No new tables or columns

**Testing**: `cargo test` with a real PostgreSQL

**Target Platform**: Linux server. macOS for development

**Project Type**: an addition to three modules

**Performance Goals**: none. Signing in is slow on purpose, because of the hash

**Constraints**: a cart never stops a sign-in

**Scale/Scope**: at most 100 lines in each cart

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Exception | 2 stories, 9 requirements. Three modules, see below |
| II. Modules own their data | Pass | Each module moves its own rows. `customer` knows nothing about carts |
| III. Local work is one transaction | Pass | The session and all moves are saved together |
| IV. Exact money | Pass | Prices are calculated at each look, as before |
| V. One path | Pass | Every way to sign in goes through one function |
| VI. Tests prove the hard cases | Pass | Two devices sign in while lines are added |
| VII. Named extension points | Pass | `customer.guest_signs_in` |
| VIII. Original code | Pass | Designed from the spec |

Checked again after the design: no other violations.

## Project Structure

```text
specs/061-cart-after-sign-in/
framework/kernel/src/access/caller.rs      # is_visitor
modules/customer/src/{guest,sign_in,api,lib}.rs
modules/cart/src/{join,store,lib}.rs
modules/cart/tests/join.rs
modules/checkout/src/{join,store,lib}.rs
modules/checkout/tests/join.rs
docs/guides/{sign-in-customers,build-a-cart}.md
```

## Complexity Tracking

| Exception | Why | Simpler way that was refused |
|---|---|---|
| Three modules | The sign-in is in one, and what moves is in two others | Only the cart: a buyer would lose the coupon code just before paying |
