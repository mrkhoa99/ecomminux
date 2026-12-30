# Implementation Plan: API description

**Branch**: `093-api-description` | **Date**: 2026-12-30 | **Spec**: [spec.md](./spec.md)

**Status**: Accepted without separate approval

## Summary

Each `Endpoint` keeps the types of its input and answer. The kernel makes JSON Schema from them, and the HTTP crate the document. A small TypeScript project makes the client.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94. TypeScript 5.9 on Node 22 or newer

**New libraries**: `schemars` (MIT). For the client `openapi-fetch` (MIT), and only for making it `openapi-typescript` (MIT)

**Testing**: `cargo test`, and `node --test` with a real shop

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | Pass | 3 stories, 9 requirements |
| II. Modules own their data | Pass | Each module describes its own types |
| III. Local work is one transaction | Pass | Nothing is saved |
| IV. Exact money | Pass | Amounts are described as text |
| V. One path | Pass | The types that do the work are the description |
| VI. Tests prove the hard cases | Pass | Every test of an endpoint also tests its description |
| VII. Named extension points | Pass | None is new |
| VIII. Original code | Pass | See [research](./research.md) |
