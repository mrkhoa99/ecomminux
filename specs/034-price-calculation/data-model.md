# Data Model: Price calculation

No tables. These types are the public contract in `pricing::api`.

## `CurrentPrice`

| Field | Meaning |
|---|---|
| `price` | for one piece, after all rules |
| `total` | for the quantity, rounded once |
| `list` | the price list that counts, or none for the base price |
| `former` | the lowest price of the 30 days before, after the same rules |
| `reasons` | how the price came about, in order |

## `Reason`

| Kind | Fields |
|---|---|
| `base_price` | `price` |
| `price_list` | `list`, `quantity` from which on it counts, `price` |
| `rule` | `code`, such as `swiss.five_cents`, `price` |

If a list counts, the base price is the first reason, or missing if the variant has none.

## The place `pricing.unit_price`

An adjustment. It gets a `PriceContext` with `market`, `currency`, `variant` and `quantity`, and a `Calculated` with the price until now.

After each rule, the price must have the currency of the market, and be from 0 to 1,000,000,000,000.
