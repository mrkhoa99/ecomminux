//! A sample project with four small modules and those for access and the audit record. Copy it to start your own.

use std::process::ExitCode;

use access::AccessControl;
use audit::Audit;
use ecomminux_kernel::{Migrator, Module};
use hello::casual_greeting::CasualGreeting;
use hello::people::People;
use hello::short_names::ShortNames;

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
    // `People` is set up first, because the others need it. Otherwise this order counts, for setup and
    // for hooks.
    ecomminux_cli::run(vec![
        Box::new(AccessControl),
        Box::new(Audit),
        Box::new(Greeting),
        Box::new(People),
        Box::new(ShortNames),
        Box::new(CasualGreeting),
    ])
}
