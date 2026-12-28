# Implementation Plan: Settings

**Branch**: `057-settings` | **Date**: 2026-12-28 | **Spec**: [spec.md](./spec.md)

**Status**: Accepted without separate approval. The maintainer asked for this

## Summary

The new module `setting` saves what staff change in one table, and reads it each time. Other modules add their settings with a hook, as they add
delivery kinds to the catalog. The framework gets only an encryption, which every module can use.

## Technical Context

**Language/Version**: Rust, edition 2024, minimum version 1.94

**Primary Dependencies**: `ring` 0.17 in the kernel. `rustls` already uses it, so nothing new is downloaded. Nobody should write an encryption themselves

**Storage**: PostgreSQL, the table `setting.value`

**Testing**: `cargo test` with a real PostgreSQL

**Target Platform**: Linux server. macOS for development

**Project Type**: a module, and a small part of the kernel

**Performance Goals**: less than 1 ms to read a setting

**Constraints**: a secret is never saved in plain text, shown or logged

**Scale/Scope**: hundreds of settings, thousands of values

## Constitution Check

| Principle | Result | How |
|---|---|---|
| I. Small specs | See below | 3 stories, 11 requirements, one module and the encryption |
| II. Modules own their data | Pass | Other modules use only `api.rs`. The framework knows nothing about settings |
| III. Local work is one transaction | Pass | One command for each change |
| IV. Exact money | Pass | No money |
| V. One path | Pass | Staff, apps and agents use the same commands and permissions |
| VI. Tests prove the hard cases | Pass | Many edits at once, and two copies |
| VII. Named extension points | Pass | The place `setting.settings` |
| VIII. Original code | Pass | Only the public documentation of Magento and MedusaJS was read, and no code |

Checked again after the design: one exception.

## Complexity Tracking

| Exception | Why | Refused instead |
|---|---|---|
| The spec also adds the encryption to the framework, and has 11 requirements | A framework part is built when a module first needs it, and this one is one file. Without a user, nobody could check it | Two specs, of which the first one does nothing that a merchant can see |

## Project Structure

```text
specs/057-settings/
modules/setting/                      # the module: declare, read, manage
framework/kernel/src/encryption.rs    # Encryption, new_key
framework/kernel/src/registry.rs      # reads the keys at the start
framework/kernel/src/command/{database,tx}.rs
framework/cli/src/{config,lib}.rs     # the command new-key
tests/start/tests/new_key.rs
shop/src/main.rs
docs/guides/{add-a-setting,encrypt-a-secret}.md
```
