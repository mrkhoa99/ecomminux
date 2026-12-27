# Contract: Replaceable services

The names are final when this spec is done.

## The owner offers a service

```rust
// api.rs
pub trait Tax: Send + Sync {
    fn tax(&self, line: &TaxLine) -> Result<Amount, CommandError>;
}

pub const TAX: Service<dyn Tax> = Service::new("tax.calculation", "Calculates the tax of a line");

// in `impl Module`
fn services(&self) -> Vec<Offer> {
    vec![TAX.offer(Arc::new(TaxTable))]
}
```

## Everybody uses it in the same way

```rust
let tax = TAX.get(tx.services())?.tax(&line)?;       // in a command
let tax = TAX.get(database.services())?.tax(&line)?; // anywhere else
```

## Another module replaces it

```rust
fn replacements(&self) -> Vec<Replacement> {
    vec![TAX.replace(Arc::new(TaxCompany::new()))]
}
```

## The operator sees the list

```text
$ ecomminux services
tax.calculation: Calculates the tax of a line
  replaced by tax_company
tax.old: Calculates the tax of a cart
  will end, use tax.calculation
  not replaced
```

Two replacements end the start with code 2:

```text
the service "tax.calculation" is replaced by more than one module: tax_company, brazil. Keep one of them
```

## Ending a service

```rust
pub const OLD: Service<dyn OldTax> =
    Service::new("tax.old", "Calculates the tax of a cart").replaced_by("tax.calculation");

if let Some(old) = OLD.replacement(database.services())? {
    // Somebody still replaces the old one. Use it until the next major version.
}
```

## Promises

1. A service has one implementation in a running program. It is the same for everybody, in any order of the modules.
2. The implementations are created once, when the program starts, and also for commands such as `ecomminux services`.
3. A replacement is never ignored silently.

## Rules for the author of a replacement

1. Creating it must not connect to anything or fail. Do that when it is used the first time.
2. It is used by many requests at the same time.
3. Follow the contract of the service. The compiler checks the types, but not what they mean.
