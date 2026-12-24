//! A sample project with two small modules. Copy it to start your own.

use std::process::ExitCode;

use ecomminux_kernel::{Migrator, Module};

struct People;

impl Module for People {
    fn name(&self) -> &'static str {
        "people"
    }
    fn migrations(&self) -> Option<Migrator> {
        Some(sqlx::migrate!("migrations/people"))
    }
}

struct Greeting;

impl Module for Greeting {
    fn name(&self) -> &'static str {
        "greeting"
    }
    fn needs(&self) -> &'static [&'static str] {
        &["people"]
    }
    fn migrations(&self) -> Option<Migrator> {
        Some(sqlx::migrate!("migrations/greeting"))
    }
}

fn main() -> ExitCode {
    // The order here does not matter. `People` is set up first, because `Greeting` needs it.
    ecomminux_cli::run(vec![Box::new(Greeting), Box::new(People)])
}
