# Research: Create a module

- **`cargo generate`** makes projects from text with gaps. It is another program to install, and its text is not tested here.
- **A library for `Cargo.toml`** (`toml_edit`) is not needed to add a line.
- **Tried here**: two modules, one with a name of 39 letters, were created from a folder inside the project. Formatting, Clippy, their tests and the tests of all modules together passed. The shop started with `gift_cards` in the state `ready`, and a request without a key was refused with 401.
- **On GitHub**, the job `client` creates a module and tests it, because this job has the program already.

- Six deliberate mistakes were all noticed: nothing is taken back, a taken name, a word of Rust, a name that stays from the example, a workspace that does not know the module, and a check that comes too late.
