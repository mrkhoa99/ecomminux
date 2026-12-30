# Explain what an order cost

Somebody asks why an order from last year cost EUR 87.31. Prices, promotions and taxes are others now, but each order keeps the facts of its moment. The shop
calculates it again from them.

With a key that has `sales.view`:

```bash
curl -H "Authorization: Bearer $KEY" http://127.0.0.1:4000/v1/admin/sales/orders/12/calculation
```

- `same` is `true` if the new result is the one of the order. Otherwise, `differences` names the parts, such as `tax`.
- `result` has the new amounts.
- `record` has the facts.

## Read the facts

| Question | Where |
|---|---|
| Why this price? | `record.discounts.lines[].reasons`: the base price, then the price list or a rule that has changed it |
| Which promotions? | `record.discounts.promotions`: all that were running, also those that did not count. A `percent` of 150000 is 15% |
| Why this shipping? | `record.shipping`: the weights, the address and the terms of the method. With `answer`, the price came from another module |
| Why this tax? | `record.tax`: the class of each product, and the rate of each class. 200000 is 20%. With `answer`, the tax came from another module |

## If something differs

Nothing in the shop changes the facts or the amounts of an order. So somebody has changed the database by hand, or a new version calculates in another way. The
order itself is what the buyer has agreed to. Do not change it to fit the new result.

Orders from before this version have no facts, and neither have [cleaned orders](delete-or-export-a-customer.md#clean-old-orders). The answer is then 404 `calculation`.

## For developers

- The record is for staff. It shows how the shop works inside, so never send it to buyers.
- What another module answers is a fact: a price rule, a shipping price, a tax. Nobody asks it again.
- **Before you change how something is calculated**, read the test `samples` of the module `checkout`. It has orders of earlier versions, and they must keep their
  result. A real change needs a new version of the record, and the old code stays for old orders.
- A new fact is a new field that may be missing, because old orders do not have it.
- In code: `sales::api::calculate_again(&database, id)`. It does not check a permission.
