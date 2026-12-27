# Contract for modules: Shipping rates

## Ask for the methods

```rust
let address = Address { country: "FR".to_owned(), postcode: Some("75001".to_owned()) };
let goods = [Goods { variant: 11, quantity: 2, value: after_discounts }];
let offer = shipping::api::shipping_rates(&database, market, &goods, &address).await?;
```

- `value` is what the whole line costs, in the currency of the market. It counts for "free from".
- Ask before the transaction of a command begins. A company can take seconds.

## Replace the calculation

```rust
fn replacements(&self) -> Vec<Replacement> {
    vec![shipping::api::RATES.replace(Arc::new(MyCompany::new()))]
}

impl ShippingRates for MyCompany {
    fn rates<'a>(&'a self, database: &'a Database, parcel: &'a Parcel) -> Answering<'a> {
        Box::pin(async move { /* ... */ })
    }
}
```

| `Parcel` | |
|---|---|
| `market`, `currency` | |
| `address` | The country is one of the market. The postcode is in large letters without spaces and hyphens |
| `goods` | Only what is shipped, with `grams` of one piece, or `None` |
| `grams()`, `value()` | Of everything together |

The answer has `methods` and `others`. Each code is there once, a price is never below zero, and always in the currency of the parcel. At most 50 methods. A wrong answer fails the request.

`OwnRates` is the calculation of this module. Use it to add something to its answer.
