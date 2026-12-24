# Agreed examples

Tests read every row of these tables. The answers were calculated separately, with Python's `decimal` module.

## Unit price times quantity (half away from zero)

| Unit price | Quantity | Total |
|---|---|---|
| 0.0125 USD | 1000 | 12.50 USD |
| 0.0125 USD | 1 | 0.01 USD |
| 0.0125 USD | -1 | -0.01 USD |
| 0.005 USD | 1 | 0.01 USD |
| 0.004999 USD | 1 | 0.00 USD |
| 33.333333 USD | 3 | 100.00 USD |
| 1.5 JPY | 1 | 2 JPY |
| 0.0005 KWD | 1 | 0.001 KWD |

## Percentages

| Amount | Percent | Half away from zero | Half to even | Toward zero |
|---|---|---|---|---|
| 19.99 USD | 8.875 | 1.77 USD | 1.77 USD | 1.77 USD |
| 0.50 USD | 25 | 0.13 USD | 0.12 USD | 0.12 USD |
| -0.50 USD | 25 | -0.13 USD | -0.12 USD | -0.12 USD |
| 1.50 USD | 25 | 0.38 USD | 0.38 USD | 0.37 USD |
| 2.50 USD | 5 | 0.13 USD | 0.12 USD | 0.12 USD |
| 999 JPY | 10 | 100 JPY | 100 JPY | 99 JPY |

## Splits

| Amount | Weights | Parts |
|---|---|---|
| 10.00 USD | 1, 1, 1 | 3.34, 3.33, 3.33 |
| 10.00 USD | 75, 25 | 7.50, 2.50 |
| -10.00 USD | 1, 1, 1 | -3.34, -3.33, -3.33 |
| 10.00 USD | 1999, 1999, 500 | 4.45, 4.44, 1.11 |
| 0.01 USD | 1, 1, 1 | 0.01, 0.00, 0.00 |
| 0.05 USD | 0, 1, 1 | 0.00, 0.03, 0.02 |
| 100 JPY | 1, 2, 3 | 17, 33, 50 |
