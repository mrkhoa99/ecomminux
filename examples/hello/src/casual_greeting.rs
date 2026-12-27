use std::sync::Arc;

use ecomminux_kernel::Module;
use ecomminux_kernel::service::Replacement;

use crate::people::{GREETER, Greeter};

/// Greets people in another way, without a change to the module `people`.
pub struct CasualGreeting;

impl Module for CasualGreeting {
    fn name(&self) -> &'static str {
        "casual_greeting"
    }
    fn needs(&self) -> &'static [&'static str] {
        &["people"]
    }
    fn replacements(&self) -> Vec<Replacement> {
        vec![GREETER.replace(Arc::new(Casual))]
    }
}

struct Casual;

impl Greeter for Casual {
    fn greet(&self, name: &str) -> String {
        format!("Hi {name}!")
    }
}

#[cfg(test)]
mod tests {
    use ecomminux_kernel::Registry;

    use super::*;
    use crate::people::People;

    #[test]
    fn the_greeting_is_casual() {
        for (modules, expected) in [
            (vec![Box::new(People) as Box<dyn Module>], "Hello Anna"),
            (vec![Box::new(CasualGreeting), Box::new(People)], "Hi Anna!"),
        ] {
            let registry = Registry::new(modules).unwrap();
            let greeter = GREETER.get(registry.services()).unwrap();
            assert_eq!(greeter.greet("Anna"), expected);
        }
    }
}
