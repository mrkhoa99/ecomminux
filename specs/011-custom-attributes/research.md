# Research: Custom attributes

Checked on 2026-12-25 with a throwaway database (PostgreSQL 18): 100,000 products and 300,000 variants with 50 values each.

## 1. Where values are saved

- **Decision**: one `jsonb` column on `product` and one on `variant`, with the code of the attribute as the key.
- One product is read with one row, however many attributes it has. An attribute costs nothing for products without it.
- **Not chosen**: a table for each kind of value, as in Magento. Reading one product needs many joins.
- **Not chosen**: a real column for each attribute. Staff would change the storage of a running shop.
- Codes never change and are never used again, so they are safe as keys. For the same reason, a choice is saved as its code, and renaming it touches no product.

## 2. Numbers and dates

- **Decision**: a number is text everywhere, such as `"1.25"`, as money is (F9). A JSON number is refused, because JavaScript would round some of them.
- A number has up to 18 digits before the point and up to 10 after it. It is compared exactly, without floating point. `1.50` is saved as `1.5`.
- A date is text too, such as `"2026-12-25"`, without a time or time zone.

## 3. A rule changes while products are saved

This is the main risk. Caller A removes the choice wool, and finds no product that uses it. At the same moment, caller B
saves a product with wool, and has checked that wool exists. Both would succeed.

- **Decision**: a save that sets values takes a lock on the table `attribute` that many can hold together. A change of an attribute takes one that excludes them. Both read only after they have the lock.
- **Tested against locks on single rows**: with 10 callers that save all the time, a rule change did not get a row lock within 5 seconds, because new savers always came first. The lock on the table waits in a fair queue, and was there after 6 to 12 ms. Saving was not slower.
- **Cost**: while the values are counted, other saves with attributes wait. That is less than 0.3 seconds in the test shop. Reads never wait, and neither do edits without attributes.

## 4. Finding values that break a new rule

| Check | Time |
|---|---|
| A number, choice, several choices or text on 100,000 products | 27 to 38 ms |
| A number on 300,000 variants | 0.29 s |
| Several choices on 300,000 variants | 0.08 s |

- **Decision**: count in one statement, without a new index. Rules change rarely, so an index would cost more than it saves.
- Only the parts of a rule that become stricter are counted. A change of a name counts nothing.
- Values of archived products count too, because those can be restored.

## 5. Saving only what changes

- **Decision**: the statement removes the given codes and adds the new values. It never writes the whole list. Values of archived attributes then stay without extra code, and come back when the attribute is restored.
- An archived attribute cannot be edited. Its values still follow its rules when it is restored.

## 6. Required values

- A product is checked when it is made active: the product itself, and each variant that is not archived.
- When an active product is edited, only what this edit breaks is refused: a value that is taken away, or a new or restored variant without the value. A product that was on sale before the attribute became required can still be edited.

## 7. Which attributes a save must read

- Only those that the request names, and the required ones if the product is active. Loading 50 takes less than 1 ms.

## 8. Results

Measured on 2026-12-25 with a release build, 100,000 products and 300,000 variants, each with 50 values.

| What | Goal | Result |
|---|---|---|
| Read one product with 3 variants, so 200 values | 50 ms | 35 ms, the slowest of 101 |
| Edit one value in each, with all 200 in the request | 50 ms | 28 ms, the slowest of 101 |
| Make a rule stricter for products | 5 s | 0.03 to 0.21 s |
| Make a rule stricter for variants | 5 s | 0.06 to 0.67 s |

The first check of each table was the slowest. With 10 callers who saved 1,000 products while 60 choices and 60 limits
were added and taken back, no saved value broke a rule.
