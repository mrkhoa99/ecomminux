# Change prices with a rule

A **rule** changes every price of the shop, such as "round to 5 cents" or "a surcharge in one market". It is a [hook](add-a-hook.md) in your own module, and counts everywhere:
in lists, on product pages, for staff and in other modules.

For prices of some variants, some days or larger quantities, you do not need a rule. Use a [price list](set-prices.md#price-lists).

## Write a rule

**1. Add a module** to your project, see [Add a module](add-a-module.md):

```rust
use ecomminux_kernel::Module;
use ecomminux_kernel::command::CommandError;
use ecomminux_kernel::hook::Hook;
use ecomminux_kernel::money::UnitPrice;
use pricing::api::{Calculated, PriceContext, UNIT_PRICE};

pub struct Swiss;

impl Module for Swiss {
    fn name(&self) -> &'static str {
        "swiss"
    }
    fn needs(&self) -> &'static [&'static str] {
        &["pricing"]
    }
    fn hooks(&self) -> Vec<Hook> {
        vec![Hook::adjust(&UNIT_PRICE, five_cents)]
    }
}

fn five_cents(context: &PriceContext, price: Calculated) -> Result<Calculated, CommandError> {
    if context.currency.code() != "CHF" {
        return Ok(price);
    }
    // Prices are in millionths, so 5 cents are 50,000.
    let micros = (price.price().micros() + 25_000) / 50_000 * 50_000;
    let rounded = UnitPrice::from_micros(micros, context.currency);
    Ok(price.change(rounded, "swiss.five_cents"))
}
```

**2. Build the index again**, because lists have a copy of the prices. Do this after each change of a rule, and after removing one:

```bash
ecomminux indexes rebuild search.products
```

Until it is ready, lists still show the prices from before.

**3. Look at a price.** The `reasons` show each step:

```bash
curl -H "Authorization: Bearer $KEY" "http://127.0.0.1:4000/v1/admin/pricing/markets/2/variants/11/price"
```

## Good to know

- A rule gets the market, the currency, the variant, the quantity and the customer group, which is `None` for a guest and in lists. It gets the price of **one piece**, after the lowest price was chosen. Lists show the price for a quantity of 1.
- **The same input must always give the same price.** Do not use the time or chance. The index would then have another price than the cart.
- Several rules work in the order of the modules in the project. `ecomminux hooks` shows it.
- Begin the reason with the name of your module. If the price stays the same, there is no reason.
- The former price of a sale goes through the same rules. If you add a rule during a sale, it is no longer what buyers paid before.
- A price below zero, in another currency or above 1,000,000,000,000 stops the calculation, and so does an error. **Nobody can then buy the variant, and the index waits**, so test your rule with all currencies.
  The log names your module.
