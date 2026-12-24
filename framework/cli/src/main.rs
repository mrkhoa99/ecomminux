//! The default project. Core modules are added here as their specs are built.

use std::process::ExitCode;

fn main() -> ExitCode {
    ecomminux_cli::run(vec![])
}
