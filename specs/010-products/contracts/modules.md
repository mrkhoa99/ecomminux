# Contract: Other modules

Everything is in `catalog::api`. Nothing else can be used from outside.

## Refuse a product

```rust
Hook::check(&BEFORE_SAVE_PRODUCT, has_barcodes)

async fn has_barcodes(mut check: Checking<'_, Product>) -> Result<(), CommandError> {
    for (n, variant) in check.input.variants.iter().enumerate() {
        if variant.barcode.is_none() {
            check.refuse(&format!("variants[{n}].barcode"), "required", "Enter a barcode");
        }
    }
    Ok(())
}
```

`Product` is the product after the change, with all its variants, also those that did not change. The place runs for
create, edit and "make active", but not for archiving and restoring.

## Add a delivery kind

```rust
impl Module for GiftCards {
    fn name(&self) -> &'static str { "gift_cards" }
    fn needs(&self) -> &'static [&'static str] { &["catalog"] }
    fn hooks(&self) -> Vec<Hook> {
        vec![add_delivery_kind(DeliveryKind::new("gift_card", "A code, sent by email", Shipped::No))]
    }
}
```

## Ask about variants

```rust
let kinds = delivery_kinds(tx.hooks())?;
let variants = variants(tx.db(), &kinds, &[501, 502]).await?;
```

Each result has `id`, `product_id`, `sku`, `for_sale` and `delivery`, which is `None` if no module offers the kind. An ID
that does not exist is not in the result. In a read, use `database.hooks()` and `database.read()`.

The answer is true at this moment. Nothing stops staff from archiving the product a second later, so placing an order
(O1) must decide how it handles that.

## Follow changes

Read the change log (F4) for `catalog.product`. A change of a variant is a change of its product.

## Promise

New fields can be added to these types, so they are `#[non_exhaustive]`. Everything else follows the rule for places in
F11: at least one more major version.
