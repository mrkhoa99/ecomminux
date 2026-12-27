# Research: Prices in the index

## 1. A price that changes by itself

**Decision**: the index has every period of a price from now on, such as "9.00 until Friday, 7.00 until Monday, then 9.00". A request reads the one of this moment.

- *A worker writes the products again when a sale begins*: 100,000 prices at midnight take minutes, and nothing happens if the worker stands still.
- *Ask `pricing` for each request*: sorting and filtering would need the prices of all products of a list.

Periods that are over stay until the product is written again. Nobody reads them.

## 2. What the price of a product is

**Decision**: the lowest among its variants, and a sign if another one costs more. The index keeps the highest price for that. It is a row of its own, because a list must sort by it. The variants have rows too,
because a filter needs one variant with the right size **and** price.

- *The lowest price among the variants that a filter finds*: more exact, but sorting would have to look at every variant of every product.

## 3. Products without a price

**Decision**: they have a row without a price. So each product has exactly one row for each moment and market, and a list can sort by an index of PostgreSQL without losing
products. Variants without a price have no row, because nothing needs it.

## 4. Kept pages

**Decision**: an answer says how long it is good. The index of PostgreSQL knows the next moment at which any price in a market changes, and all pages of this market end then.

- *The next change of the products on the page*: not enough for a page that is sorted by price, because another product can move onto it.
- It clears more than needed, but only when a sale begins or ends. That is a few times in a day.

The time that is left is calculated by the database, so the clocks of the servers may differ.

## 5. Which pages a new price clears

**Decision**: one more tag, `search.prices:M:K`, with the market and the category. It is on pages that are sorted or filtered by price, and on the numbers of the filters. A page that only
shows the product has the tag `search.product:P` already, which a new price now clears too.

The index compares the periods from now on. A period that is over is no difference.

## 6. The first changes, and those of price lists

**Decision**: `pricing.price_list` gets the action `period_changed`, beside `edited`. A new name for a list then writes no products. A new period writes all products of the list, after the
products that were changed themselves.

## 7. Fast enough

The first version missed SC-002 and SC-003: filters took 1 second. There were two main reasons.

- PostgreSQL has statistics for the two halves of a table, but none for the whole one. So it expected 1,000 times too many rows, and read all prices. **Decision**: a request
  names the half that it reads, such as `search.price_0`. This is also right for the tables that were there before.
- A filter for prices looked at the variants of each product in the order of the list. **Decision**: the lowest and the highest price of the product leave out most of
  them before that.

Counting got three changes more.

- Without a filter for variants, the lowest and the highest price of each product are enough for the range. The prices of the variants are not read.
- The filters for variants are checked once for each product, and not for each of its values. PostgreSQL also keeps the list of products, and does not find it twice.
- PostgreSQL expects far too few values, and would sort them on the disk. Such a request switches sorting off, so it counts them in memory where it can.

## 8. Results

Measured on a laptop with a release build: 200,000 products with 3 variants, 4 channels, 2 languages, over HTTP. `speed.rs` has the list of requests. PostgreSQL ran in a container
with 2 processors.

| What | Time | Goal |
|---|---|---|
| Usual lists, also sorted or filtered by price | 95 of 100 within 23 ms, most kinds 2 to 7 ms | 50 ms (SC-002) |
| The slowest list: a number that no product has, by price | 1.8 s | 2 s (SC-002) |
| The filters of a category with 5,000 products, with up to four filters, or a rare word | 95 of 100 within 182 ms | 300 ms (SC-003) |
| The filters of the whole shop | 1.7 s | |
| The slowest filters: the whole shop, with 100 ranges and all other filters | 2.7 s | 3 s (SC-003) |
| Another period for a price list with 10,000 prices | 1.6 s | 30 s (SC-004) |
| 1,000 random requests, compared with a simple program | all equal | SC-001 |
| Build the index for the first time, and again | 43 s, 48 s | 120 s (spec 026) |

The index needs 1.2 GB. The two slowest requests are close to their goals.
