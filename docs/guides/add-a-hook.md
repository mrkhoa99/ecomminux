# Add a hook

A hook adds a small rule to another module, without a change to that module. It joins in at a named **place**. There
are two kinds:

- A **check** can refuse, such as "a product needs a barcode".
- An **adjustment** changes a value, such as "10% off for wholesale".

To see all places in a project and what runs there:

```bash
cargo run -p hello -- hooks
```

## Refuse something

This guide adds a module that refuses names with digits, to the sample project in `examples/hello`. Compare it with
`examples/hello/src/short_names.rs`.

**1. Write the module** in `examples/hello/src/no_digits.rs`:

```rust
use ecomminux_kernel::Module;
use ecomminux_kernel::command::CommandError;
use ecomminux_kernel::hook::{Checking, Hook};

use crate::people::{AddPerson, BEFORE_ADD};

pub struct NoDigits;

impl Module for NoDigits {
    fn name(&self) -> &'static str {
        "no_digits"
    }
    fn hooks(&self) -> Vec<Hook> {
        vec![Hook::check(&BEFORE_ADD, has_no_digits)]
    }
}

async fn has_no_digits(mut check: Checking<'_, AddPerson>) -> Result<(), CommandError> {
    if check.input.name.contains(|c: char| c.is_ascii_digit()) {
        check.refuse("name", "has_digits", "Enter a name without digits");
    }
    Ok(())
}
```

**2. Add it to the project.** In `examples/hello/src/lib.rs`:

```rust
pub mod no_digits;
```

In `main`, add this to the list:

```rust
Box::new(hello::no_digits::NoDigits),
```

**3. Look at the list again.** The place `people.before_add_person` now has two hooks:

```bash
cargo run -p hello -- hooks
```

If several checks refuse, the caller gets all reasons at once, and nothing is saved.

A check can read data, also what the command has written so far:

```rust
let count: i64 = sqlx::query_scalar("SELECT count(*) FROM no_digits.exception")
    .fetch_one(check.db().await?)
    .await?;
```

## Change a value

An adjustment is a normal function. It gets the value of the hook before, and returns the new one:

```rust
Hook::adjust(&PRICE, wholesale_discount)

fn wholesale_discount(context: &PriceContext, price: Amount) -> Result<Amount, CommandError>
```

It cannot read the database, so the same input always gives the same price. It gets what it needs from the place.

## The order

Hooks run in the order of the modules in `main`, but a module always comes after those that it needs. To change the
order, change the list. There are no priority numbers.

## Offer a place

Only the owner of a command can offer a place in it. This is `examples/hello/src/people.rs`:

```rust
pub const BEFORE_ADD: CheckPlace<AddPerson> =
    CheckPlace::new("people.before_add_person", "Before a person is added");
```

1. List it in `places()`. Without that, the command fails.
2. Run it in the command: `BEFORE_ADD.run(tx, self).await?;`
3. For an adjustment, use `AdjustPlace::new(name, description, rule)` and
   `PRICE.run(database.hooks(), &context, price)?`. In a command, use `tx.hooks()`. The rule is checked after each hook.

A place is a promise to other developers. If its input has its own type, add `#[non_exhaustive]`, so that you can add
fields later. For any other change, add a new place, and mark the old one:

```rust
pub const OLD: CheckPlace<AddPerson> =
    CheckPlace::new("people.add", "Before a person is added").replaced_by("people.before_add_person");
```

Run both, for at least one more major version of the platform. The start warns about each hook at the old place.

## Rules

- A check cannot change data. PostgreSQL refuses it. To react after a change, [follow the change log](follow-changes.md).
- Never call a network service. The transaction holds locks, and the time counts for the limit of the command.
- A check can run more than once, so do not keep results outside it.
- A hook that fails stops the command. It is never skipped, because a skipped check could let a forbidden change through.
- Read only your own module's tables. The place gives you the data of its owner.
- Never put personal data in a message.
