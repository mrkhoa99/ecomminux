# Data Model: Calculation record

## `sales.calculation`

| Column | Rules |
|---|---|
| `purchase_id` | The order. One for each |
| `record` | The facts as JSON |

No command changes it. Orders from before have no row.

## The record, version 1

| Part | From | Facts |
|---|---|---|
| `discounts` | `promotion` | For each line: variant, product, its categories that count, quantity, price and how it came about. The promotions that were running |
| `shipping` | `shipping` | The method, the address, the weights, and its terms, or the price that another module has given. Null if nothing is shipped |
| `tax` | `tax` | The country, the time, whether prices include tax, the class of each line, and the rate of each class, or the answer of another module |
