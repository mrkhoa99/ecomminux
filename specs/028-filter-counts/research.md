# Research: Filter counts

## 1. One request or two

**Decision**: `GET /v1/search/filters`, with the fields of `/v1/search/products` but without `sort`, `after` and `limit`. Counting must look at
every product of a list, and a page only at 24. So the list does not wait, and the next page does not count again.

## 2. A value does not count its own filter

**Decision**: one query looks at each product once, and notes which filters it does not fulfil. None: it counts for all values. Exactly
one: it counts only for the values of that filter. More: it counts for nothing. For variants, it is the same with the filters
of the product and the variant together.

- *One query for each filter*: simple, but ten filters would take eleven times as long.

## 3. Counting without new storage

Tried with 200,000 products and 600,000 variants, for the whole shop with one process:

| Way | Time |
|---|---|
| Values of products | 0.28 s |
| Values of variants, each product once | 0.87 s |
| The same with all values of its variants in the row of the product | 0.26 s |

**Decision**: the second way. A usual category is small, and takes about 0.1 s. The third one needs a longer rebuild and more storage, and helps only
as long as no filter for variants is chosen. It can come later without a change for clients.

## 4. Names

**Decision**: the catalog gives them for the values in the answer. The index has options in small letters to compare them. The answer needs the
real spelling, so it is taken from one of the counted products.

## 5. Results

Measured on a laptop with a release build: 200,000 products with 3 variants, 4 channels, 2 languages, over HTTP. `speed.rs` has the
list of requests.

| What | Time | Goal |
|---|---|---|
| A category with 5,000 products, with up to four filters, or a rare word | 95 of 100 within 164 ms | 300 ms (SC-001) |
| A category with 100,000 products | 1.2 s | |
| The whole shop | 1.9 s | |
| The slowest request: the whole shop, with 100 ranges and four filters | 2.9 s | 3 s (SC-002) |
| 1,000 random requests, compared with a simple program | all equal | SC-003 |

The slowest one is close to its goal. If shops need more, the third way in section 3 is the next step.

Two things were changed after measuring:

- PostgreSQL found out for each value again which filters a product does not fulfil. Now it does so once for each product: 0.16 s and not 3.3 s
  for a category with four filters. In the first measurement, the statistics about one table were missing too.
- A visitor can send 50 ranges for each number or date. That took 7 s. Now PostgreSQL makes one value of all ranges first. The lists of X3 use it
  too: 0.3 s and not 1.1 s for such a request.
