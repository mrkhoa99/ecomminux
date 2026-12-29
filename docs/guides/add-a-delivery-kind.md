# Add a delivery kind

Each variant of a product has a **delivery kind**, which says how the buyer gets it. `shipped` and `virtual` are built in.
The module `download` adds `download`, see [Sell downloads](sell-downloads.md).
This guide adds "gift card" to the default project, without a change to the catalog. You need Rust 1.94 or newer.

**1. Write the module** in `shop/src/gift_cards.rs`:

```rust
use catalog::api::{DeliveryKind, Shipped, add_delivery_kind};
use ecomminux_kernel::Module;
use ecomminux_kernel::hook::Hook;

const GIFT_CARD: DeliveryKind =
    DeliveryKind::new("gift_card", "A code, sent by email", Shipped::No);

pub(crate) struct GiftCards;

impl Module for GiftCards {
    fn name(&self) -> &'static str {
        "gift_cards"
    }
    fn hooks(&self) -> Vec<Hook> {
        vec![add_delivery_kind(GIFT_CARD)]
    }
}
```

**2. Add the framework** to `[dependencies]` in `shop/Cargo.toml`:

```toml
ecomminux-kernel.workspace = true
```

**3. Add it to the project** in `shop/src/main.rs`:

```rust
mod gift_cards;
```

```rust
ecomminux_cli::run(vec![Box::new(Catalog), Box::new(gift_cards::GiftCards)])
```

**4. Look at the list.** The place `catalog.delivery_kinds` now has the module `gift_cards`:

```bash
cargo run --bin ecomminux -- hooks
```

Staff can now create a variant with `"delivery": "gift_card"`, and `GET /v1/admin/catalog/delivery-kinds` shows the new kind.

## Good to know

- The kind says only whether something is shipped. Sending the code after payment is the work of your module, when orders
  exist (spec O2).
- The name is saved with each variant, so do not change it later. If you remove the module, its variants can still be
  read, but may not be sold.
- Two modules cannot add the same name. The first request to the catalog then fails, and the log names the second module.

## Refuse a product

To add a rule, such as "every variant needs a barcode", use the place `BEFORE_SAVE_PRODUCT`. The
[contract](../../specs/010-products/contracts/modules.md) has an example, and [Add a hook](add-a-hook.md) explains hooks.
