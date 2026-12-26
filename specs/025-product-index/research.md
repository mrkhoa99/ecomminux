# Research: Product index

## 1. Where is the index?

**Decision**: in a new module `search`. Prices (P4) and stock will be in the index too, and those modules need the catalog.
An index inside the catalog would have to know modules that depend on it.

## 2. One row for each channel and language?

**Decision**: yes, with the name and values that count there. So a list can be filtered and sorted with one index of
PostgreSQL. A shop with 10 channels and 4 languages has 40 rows for each product.

- *One row for each product, and look up special values when reading*: a list that is sorted by name would have to look at
  every product.
- *Rows only where something is special*: every search would have to combine up to 6 rows in the right order.

Variants and categories are the same everywhere, so they have tables of their own without a channel.

## 3. Which products does a change concern?

**Decision**: the catalog answers this, because it knows its rules. So that it can answer exactly, these commands write
one more entry in the change log:

| Change | Entry |
|---|---|
| Products are put into a category, moved or removed | `catalog.product`, `categories_changed` for each |
| Others get a new place, because there was no room | `catalog.category`, `places_changed` |
| A category becomes visible or hidden | `catalog.category`, `visibility_changed` |
| It gets another parent | `catalog.category`, `parent_changed` |
| A market starts or stops to offer all products | `catalog.market`, `offers_all_changed` |
| An attribute becomes public or not | `catalog.attribute`, `visibility_changed` |

- *Write all products again at every change of a category*: another name for the category "Clothes" would write half of the
  shop again.
- *An entry for each product that is concerned*: hiding a category would write 100,000 entries in one transaction.

A deleted category is gone from the catalog, so the index itself looks for its products, in **both** places. During a
rebuild, only the new place may have the category.

## 4. Closed channels

**Decision**: they are in the index. Staff prepare a channel for days, and opening it must not take minutes. Who reads the
index asks the catalog whether the channel is open. That is one row.

## 5. Results

Measured on a laptop with a release build: 20,000 products with 3 variants, in 4 channels and 2 languages (160,000 rows).

| What | Time | Goal |
|---|---|---|
| Write one edited product | 4 ms, at most 10 ms | 2 seconds (SC-001) |
| The same with the real program, with the time until the worker looks | about 0.2 s | |
| Hide a category with 10,000 products | 1.2 s | 30 seconds (SC-003) |
| Build the whole index | 2.0 s, 46 MB | |
| Read one product over HTTP | 2 ms | |

SC-002: three rows of random changes, with 640 accepted commands each, and one with four callers at the same time and a
worker that is stopped every 0.7 seconds. After each part, the index was equal to a new one. At the end, it was also equal to
the answers of the other requests of the catalog, which do not share its code.
