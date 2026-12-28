# Research: Calculation record

## 1. Facts, not only results

**Decision**: the order keeps what the calculation got. Prices with their reasons, promotions, the terms of the chosen shipping method, weights, and tax rates.

**Rationale**: results alone cannot be checked. **Refused**: old versions of all settings. Every module would need them for ever, and one missing row would make
an order impossible to explain.

## 2. Where facts end

**Decision**: what the core calculates is calculated again. What another module or a company has answered is a fact: a changed price, a shipping price, a tax.

**Rationale**: a module can be removed, and a company answers with the prices of today.

## 3. Each module has its own part

**Decision**: `promotion`, `shipping` and `tax` give a record with their answer. Others can save it and calculate again with it, but not look inside.

**Rationale**: the facts come from the same reading as the answer, so they always fit together. Reading them again later could give other ones.

## 4. In the order of the calculation

**Decision**: the new discounts give the values for shipping and tax, as in a cart. The record does not have these values.

**Rationale**: if the record had them, a mistake in the middle would not be seen.

## 5. Later changes of the code

**Decision**: a version in each record, and examples of each version in the tests. If the calculation must change, there is a new version, and the old code stays
for old records.
