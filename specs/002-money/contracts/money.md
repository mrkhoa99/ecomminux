# Contract: Money

The names are final when this spec is done.

```rust
use ecomminux_kernel::money::{Amount, Currency, Rate, Rounding, UnitPrice};

let usd: Currency = "USD".parse()?;

// Amounts
let price = Amount::parse("19.99", usd)?;     // or Amount::from_minor(1999, usd)
let total = price.add(shipping)?;             // also: subtract, multiply(quantity), negate
let order = total.compare(limit)?;            // Less, Equal or Greater
let sum = Amount::sum(usd, line_totals)?;     // an empty list gives zero
price.minor();                                // 1999
price.to_string();                            // "19.99 USD"

// Splits: the parts always add up
let parts = discount.split_evenly(3)?;
let parts = discount.split_by(&[7500, 2500])?;

// The only two places that round. The rule is always named
let screws = UnitPrice::parse("0.0125", usd)?;
let line = screws.total(1000, Rounding::default())?;         // 12.50 USD
let tax = price.percentage(Rate::percent("8.875")?, Rounding::HalfEven)?;
```

## Promises

1. No result is ever cut, wrapped or silently rounded. A calculation that cannot be exact asks for a rule, and one that cannot be held returns an error.
2. Two currencies in one calculation return `CurrencyMismatch`. There is no `<` or `>` for amounts, only `compare`.
3. `==` is allowed, because its answer is always correct: USD 1 is not EUR 1.
4. The same input always gives the same result.

## JSON

```json
{ "amount": "12.50", "currency": "USD" }
```

The amount is text with exactly the currency's decimals. When reading, fewer decimals are accepted, and more
decimals, JSON numbers, spaces, `+`, `1e3` and `1,000.00` are refused. A unit price has the same form, with up to
6 decimals.

## Storage

Save `minor()` or `micros()` in a `bigint` column and `Currency` in a `text` column. `Currency` can be used
directly in sqlx queries. See the column names in [data-model.md](../data-model.md).
