# Research: Search and filters

## 1. Where to search

**Decision**: PostgreSQL, with a GIN index over the words of each product. The constitution makes it the only required service.

- *A search engine*: better for misspelled words and for the best match first. It can replace this one later, behind the same request.

## 2. Words

**Decision**: a function in the database makes words from a text: compatible forms (NFKD) without accents, small letters, split at
everything that is not a letter or digit. The index and the search use the same function. `đ`, `ø`, `ł`, `ß` and similar letters have no
accent for Unicode, so they are replaced by name.

- *The text search configurations of PostgreSQL*: they join and cut words by the rules of one language, and read `S-12` as a negative number.
- *The extension `unaccent`*: another thing to install.

Options are compared without regard to capital letters only. In some languages, two colours differ just by an accent.

## 3. Filters in one field

F9 allows each field once, and refuses unknown ones. So all filters are in `attributes` and `options`, as in
`attributes=material:leather,cotton;width:10..200`. Names of options are free texts, so `\` before a character takes away its meaning.

- *One field for each attribute*: an attribute could have the name of a field such as `sort`.
- *JSON*: hard to read in an address, and every character of it must be escaped.

## 4. How a filter is found

**Decision**: each product and each variant has a list of short texts, such as `material=leather`, with a GIN index. Numbers and dates
from one value to another are compared in the values themselves.

## 5. Which channel is open

**Decision**: each request asks the catalog. It is one row by its ID. The same request finds the language.

## 6. Results

Measured on a laptop with a release build: 200,000 products with 3 variants, 4 channels, 2 languages, pages of 24 over HTTP.
`speed.rs` has the list of requests.

| What | Time | Goal |
|---|---|---|
| Usual requests: categories, words, filters, orders, later pages | 95 of 100 within 31 ms, most kinds 2 to 5 ms | 50 ms (SC-001) |
| The first request of a kind, when PostgreSQL must read the disk | up to 0.25 s | |
| The slowest request: filters that no product has, by name | 0.7 s | 2 s (SC-002) |
| 1,000 random requests, compared with a simple program | all equal | SC-003 |

The index needs more time and storage than with version 1:

| What | Version 1 | Version 2 |
|---|---|---|
| Rebuild of 200,000 products while staff edit | 23 s | 43 s |
| Slowest edit during a rebuild, or for a new channel | 1.0 s | 1.4 s |
| Storage for 20,000 products | 46 MB | 85 MB |

The goals of X2 are still reached. Its goal for a page of a category (50 ms at every moment) is about reading the index, which took at
most 43 ms in two runs. The complete request usually took 3 ms, and at most 58 ms, while the index was rebuilt.

Two things were changed after measuring:

- The words of a name are found once for each different name of a product, not for each channel and language. The first build of
  200,000 products went from 48 to 39 seconds.
- A list is read by one process of PostgreSQL. It often started two more for 24 products, which took twice as long.

## 7. After an update

The lists answer `503` until version 2 of the index is complete. It is built when the last worker of the old program has stopped, and at
least a minute after the last rebuild. Tried with the program from before this spec: it went on reading and editing meanwhile.
