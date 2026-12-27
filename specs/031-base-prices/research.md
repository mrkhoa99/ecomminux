# Research: Base prices

## 1. How a price is saved

**Decision**: a whole number of millionths, and the currency, for each variant and market. `UnitPrice` of the kernel has this form already.

- *Amounts in the smallest unit of the currency*: USD 0.0125 for a screw would not fit.
- *Only the number, because the market has the currency*: one read could then show a number with a wrong currency after a mistake. The constitution also asks
  that every amount carries its currency.

## 2. One market for each request

**Decision**: `SetBasePrices` changes many variants in one market. A client that edits a product in three markets sends three requests.

- *Any mixture of variants and markets*: the check of the currency and the messages would be harder to understand, and hardly any screen needs it.

## 3. Nobody overwrites a change that they have not seen

**Decision**: each price has a version from a sequence. The caller sends the one that it has read, or none if there was no price. A sequence never gives the same number
twice, so a price that was removed and set again has another version.

- *A version for each market*: two staff members who edit different products would disturb each other.
- **A file has no versions.** The other program decides about the prices that it sends, as for products (C7).

## 4. Loading again

**Decision**: a line is compared with the saved prices, 100 lines at once. If all are equal, no command runs.

- *A fingerprint of the line, as for products*: a product has many parts, so comparing them is slow. A line of prices has a few numbers. Comparing them is always right,
  also after staff have changed a price.

## 5. Missing prices

**Decision**: the catalog gives the variants that a market could sell, in parts, and `pricing` takes away those with a price, until the page is full.

- *One query over both modules*: fast, but it breaks principle II.
- *A list that is kept*: it must change with every offer, state and market. That is much work for a page that staff open now and then.

**What could be sold?** The product is active, the variant is not archived and its delivery kind is known. A channel of the market offers it, open or not. If the market
has no channel yet, its own setting counts.

## 6. Locks

**Decision**: a command locks the prices that exist, in the order of variant and market, and then adds the new ones in the same order. If somebody else was faster to add
one, the command ends with a conflict. Markets never change their currency, and variants are never deleted, so neither needs a lock.

## 7. Results

On a laptop, with PostgreSQL in a container.

| Criterion | Result |
|---|---|
| SC-001 | 100,000 variants with 2 prices each: 97 seconds. Again without changes: 2 seconds |
| SC-002 | only the last of 100,000 variants has no price: 0.9 seconds |
| SC-003 | 100 prices: half within 0.5 ms, 99% within 0.8 ms |
| SC-004 | 10 callers and 200 accepted changes each time: none lost, and no deadlock |
