# Plan: Create a module

- **The example is real code.** `examples/new_module` is a module of this workspace, so each change of the platform compiles, checks and tests it. The command has its files inside, and replaces the names. Text with gaps would be tested only after it is filled in.
- **The shop is a library with a small program.** `shop/src/lib.rs` has the list. The tests of all modules used a second list, which a new module would have broken. Now they use the same one.
- The command edits three files by adding one line each. It keeps comments and order, so it does not need a library for TOML.
- Everything is read and checked first. If writing fails later, the old text is written back, and the new folder is removed.
- A name is taken if it is in `Cargo.lock`, because a module is also a crate.

**Constitution**: the command is a tool for developers and has no table, so it belongs to the framework. The framework uses the example only as text, and no module. No new library.
