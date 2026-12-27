# Contract for modules: Tax calculation

## Ask for the tax

```rust
let order = Order {
    market,
    address: Address { country: "FR".to_owned(), postcode: None },
    lines: vec![TaxLine { variant: 11, value: after_discounts }],
    shipping: Some(shipping),
    at: None,
};
let taxes = tax::api::taxes(&database, &order).await?;
```

- A `value` is what the whole line costs, as the shop shows it: with tax if the prices of the market include it. It is not below zero.
- `at` is the moment that counts. `None` means now.
- Ask before the transaction of a command begins. A tax company can take seconds.

## Replace the calculation

```rust
fn replacements(&self) -> Vec<Replacement> {
    vec![tax::api::CALCULATION.replace(Arc::new(MyTaxCompany::new()))]
}

impl TaxCalculation for MyTaxCompany {
    fn tax<'a>(&'a self, database: &'a Database, asked: &'a Taxable) -> Answering<'a> {
        Box::pin(async move { /* ... */ })
    }
}
```

`Taxable` has the market, its currency, whether prices include tax, the address, the moment, the shipping and its class, and each line with its variant, product, class and value.

The answer is a `Taxed`:

| Field | Rule |
|---|---|
| `lines` | one `Part` for each line, in the same order |
| `shipping` | parts whose values add up to the shipping. Without shipping, none |

A `Part` has a `rate`, a `value` and a `tax`. The value of a line stays as it was asked. A rate and a tax are not below zero. If prices include tax, a tax is not more than the value. A wrong answer fails the request.

`OwnTax` is the calculation of this module. Use it for the countries that the company does not do.
