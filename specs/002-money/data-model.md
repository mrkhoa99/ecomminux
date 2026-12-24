# Data Model: Money

| Type | Holds | Limits |
|---|---|---|
| `Currency` | A code and its number of decimals | One of the 165 supported codes, 3 capital letters |
| `Amount` | `minor`: 64-bit whole number of the smallest unit, and a currency | -9,223,372,036,854,775,808 to 9,223,372,036,854,775,807 units |
| `UnitPrice` | `micros`: 64-bit whole number of millionths, and a currency | Up to 6 decimals |
| `Rate` | 64-bit whole number of millionths. 100% is 1,000,000 | Up to 4 decimals of a percent |
| `Rounding` | `HalfAwayFromZero` (default), `HalfEven`, `TowardZero` | |

`Amount` and `UnitPrice` can be negative. A module that needs zero or more checks it itself.

## In the database

There is no table in this spec. Modules follow these column rules:

| Value | Column | Example |
|---|---|---|
| Amount | `<name>_minor bigint` | `total_minor = 1250` |
| Unit price | `<name>_micros bigint` | `price_micros = 12500` |
| Currency | `currency text` | `USD` |

Amounts in the same row share one `currency` column.

## Errors

| Error | When |
|---|---|
| `UnknownCurrency` | The code is not in the table |
| `CurrencyMismatch` | Two currencies in one calculation. Names both |
| `TooLarge` | The result does not fit |
| `TooManyDecimals` | More decimals than the currency or type allows |
| `InvalidNumber` | The text is not a plain decimal number |
| `InvalidSplit` | No parts, or every weight is zero |
