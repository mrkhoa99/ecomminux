//! The program of the default project. Its modules are in `lib.rs`.

use std::process::ExitCode;

fn main() -> ExitCode {
    ecomminux_cli::run(shop::modules())
}
