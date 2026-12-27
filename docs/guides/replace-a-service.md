# Replace a service

A **service** is a part of a module that another module can replace as a whole, such as the tax calculation. The owner has its own
implementation. If a module brings a replacement, the whole project uses that one.

| You want to | Use |
|---|---|
| Refuse something, or change a result a little | [A hook](add-a-hook.md) |
| Do the whole work in another way | A service |
| Add one more to a list, such as a new delivery kind | The hook that its owner offers for this |

To see all services in a project, and which ones are replaced:

```bash
cargo run -p hello -- services
```

## Replace one

The sample project in `examples/hello` greets people. This module greets them in another way, and the module `people` is not changed. It
is `examples/hello/src/casual_greeting.rs`:

```rust
use std::sync::Arc;

use ecomminux_kernel::Module;
use ecomminux_kernel::service::Replacement;

use crate::people::{GREETER, Greeter};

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
```

It is in the list of modules in `main`, as every module. The order does not matter for services.

If two modules replace the same service, the program does not start:

```text
the service "people.greeter" is replaced by more than one module: casual_greeting, formal_greeting. Keep one of them
```

## Offer one

Only the owner can offer a part of its module. This is `examples/hello/src/people.rs`:

```rust
pub trait Greeter: Send + Sync {
    /// `name` is not empty. The answer is one line of text.
    fn greet(&self, name: &str) -> String;
}

pub const GREETER: Service<dyn Greeter> = Service::new("people.greeter", "Greets a person");
```

1. List it with your own implementation in `services()`: `vec![GREETER.offer(Arc::new(Hello))]`. Without that, using it fails.
2. Use it: `GREETER.get(database.services())?.greet(&name)`. In a command, use `tx.services()`. Never call your own implementation
   directly, or a replacement counts only in some places.
3. Say in the comments of the trait what the values mean, and whether it may ask another company. The compiler checks only the types.
4. Check the answer as you check input from outside. A tax below zero is a mistake of the replacement, but the order is yours.

If a function of the service must wait for something, give back a future. A trait that is used in this way cannot have an `async fn`:

```rust
type Answering<'a, T> = Pin<Box<dyn Future<Output = Result<T, CommandError>> + Send + 'a>>;

fn rates<'a>(&'a self, parcel: &'a Parcel) -> Answering<'a, Vec<Rate>>;

// in an implementation
Box::pin(async move { /* ... */ })
```

## Change one later

A service is a promise to other developers. A new function in the trait is not a breaking change if it has a default body. For any other
change, add a new service, and mark the old one:

```rust
pub const OLD: Service<dyn OldGreeter> =
    Service::new("people.old_greeter", "Greets a person").replaced_by("people.greeter");
```

For at least one more major version of the platform, first ask whether somebody still replaces the old one:

```rust
if let Some(old) = OLD.replacement(database.services())? {
    // Use it, and not the new one.
}
```

The start warns about each replacement for the old one.

## Rules for a replacement

- Creating it must not connect to anything. It is also created for commands such as `ecomminux services`.
- Many requests use it at the same time.
- Do not call another company if the service is used in a command. The transaction holds locks, and the time counts for its limit.
- Read only your own module's tables. The service gives you the data of its owner.
- Never put personal data in a message or in the log.
