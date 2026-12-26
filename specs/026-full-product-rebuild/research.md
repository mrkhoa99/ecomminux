# Research: Full product rebuild

## 1. A change that concerns everything

**Decision**: the first 500 records are written at once. All others go into a list in the database, and each step of the
worker writes 500 of them after it has looked for new changes. The module puts the changed records first.

- *Start a rebuild*: it must wait until the old copy of the last rebuild is gone, up to a minute, and writes everything into
  a new copy. A category with 100,000 products would still need another way.
- *Only remember "everything", and a position*: less to store, but it is a second way beside the list for categories.
- *Split the change log entry*: the reader would have to remember a position inside of a change.

A list of a million IDs is written in a few seconds. That is once for each large change.

## 2. Slow reads after a rebuild

PostgreSQL plans a read with statistics about the table. An emptied and filled partition has none until its own service comes
by, which is up to a minute or more. Until then, it read all 50,000 products of a category to show 24.

**Decision**: `ANALYZE` for the tables of the new copy, right before the change to it. It reads a sample, so it needs less than
a second, also for large tables. The index names its tables for this, because the engine does not know them.

## 3. More workers for one rebuild

**Refused for now**: one worker writes about 10,000 products in a second. The limit is the database on a laptop, not the
program. If a shop needs more, parts of the catalog could be built at the same time later, without a change for modules.

## 4. Tables that are in use

A test for this failed first: while a backup read the index, no edit arrived for as long as the backup took. The same was true
while PostgreSQL cleaned up a table of the new copy. In a run with 1,000,000 products, that happened three times.

**Decision**: the worker waits 200 ms for a lock. Then it goes on with edits, and tries again after 5 seconds.

- *Do not wait at all*: in a busy shop, somebody reads at every moment, and a rebuild would never begin.
- *Wait longer*: PostgreSQL lets new readers wait behind the worker, so shoppers would notice it.

## 5. Results


Measured on a laptop with a release build, 4 channels and 2 languages. During all of it, staff edited one product after the
other, and shoppers read the first page of a category with half of all products.

| What | 200,000 products | Goal | 1,000,000 products |
|---|---|---|---|
| Rebuild | 23 s | 2 minutes (SC-001) | 2 min 23 s |
| Slowest edit during it | 0.5 s | 2 s (SC-002) | 0.8 s |
| All products for a new channel | 32 s | | 2 min 53 s |
| Slowest edit during it | 1.0 s, before this spec 26 s | 2 s (SC-002) | 5.3 s |
| Usual edit during it | 0.07 s | | 0.08 s |
| A page of the category | 0.5 ms, at most 39 ms | 50 ms (SC-003) | 0.6 ms, at most 0.8 s |

The numbers for 1,000,000 products are from before the change in section 4. They show the limit of this design: one edit waits
while the list of a million products is written.
