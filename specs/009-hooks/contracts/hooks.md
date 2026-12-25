# Contract: Hooks

The names are final when this spec is done.

## The owner offers a place

```rust
// api.rs
pub const BEFORE_SAVE: CheckPlace<Product> =
    CheckPlace::new("catalog.before_save_product", "Before a product is saved");

pub const PRICE: AdjustPlace<PriceContext, Amount> =
    AdjustPlace::new("pricing.price", "The price of one unit", is_valid_price);

// in `impl Module`
fn places(&self) -> Vec<Place> {
    vec![BEFORE_SAVE.into()]
}

// in a command
BEFORE_SAVE.run(tx, &product).await?;

// anywhere
let price = PRICE.run(database.hooks(), &context, price)?;
```

`is_valid_price` is `fn(&PriceContext, &Amount) -> bool`, and runs after each adjustment. In a command, use
`tx.hooks()`.

## Another module adds a hook

```rust
fn hooks(&self) -> Vec<Hook> {
    vec![
        Hook::check(&catalog::BEFORE_SAVE, needs_barcode),
        Hook::adjust(&pricing::PRICE, wholesale_discount),
    ]
}

async fn needs_barcode(mut check: Checking<'_, Product>) -> Result<(), CommandError> {
    if check.input.barcode.is_none() {
        check.refuse("barcode", "required", "Enter a barcode");
    }
    Ok(())
}

fn wholesale_discount(context: &PriceContext, price: Amount) -> Result<Amount, CommandError> { /* ... */ }
```

`check.caller()` gives the caller, and `check.db().await?` a connection that can only read.

## The operator sees the list

```text
$ ecomminux hooks
catalog.save (check): Before a product is saved
  will end, use catalog.before_save_product
  no hooks
catalog.before_save_product (check): Before a product is saved
  1. barcodes
  2. suppliers
pricing.price (adjustment): The price of one unit
  no hooks
```

## Replacing a place

```rust
pub const OLD: CheckPlace<Product> =
    CheckPlace::new("catalog.save", "Before a product is saved").replaced_by("catalog.before_save_product");
```

## Promises

1. Hooks run in the order of the modules in `main`, but a module always comes after those that it needs.
2. All checks of a place run, and the caller gets all problems. A hook is never skipped.
3. A check cannot change data. PostgreSQL refuses it.
4. A new field in the input of a place is not a breaking change, so the owner marks the type with `#[non_exhaustive]`. Any other change needs a new place.

## Rules for the author of a hook

1. Do not call a network service. The transaction holds locks.
2. A check can run more than once, so do not keep results outside it.
3. Never put personal data in a message.
4. To react after a change, follow the change log.
