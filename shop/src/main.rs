//! The default project, with all core modules. Your own project has a list like this one.

use std::process::ExitCode;

use catalog::Catalog;

fn main() -> ExitCode {
    ecomminux_cli::run(vec![Box::new(Catalog)])
}
