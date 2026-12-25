# Reindexing a large catalog: how Magento does it

*Source: Magento Open Source, commit `8a698c4`, December 2026.*

Magento stores product attributes in EAV tables: one table for text, one for decimals, one for integers, and so on. Merchants can add attributes without changing the schema. But a simple question, "show red shirts under $30, sorted by price", would need many joins.

So Magento prepares the answers in advance. An **index** here is not a database B-tree. It is a table or search document, calculated from source data and ready to read.

## Why it gets large

The price index holds a row for each combination of product, website and customer group. For example:

```text
500,000 products x 5 websites x 10 customer groups = 25,000,000 rows
```

If a merchant changes one price, rebuilding 25 million rows makes no sense. Magento needs two methods: a small update for daily changes, and a safe full rebuild.

## Method 1: incremental updates with a changelog

In "Update by Schedule" mode, Magento creates triggers on the source tables. The price index watches seven tables, listed in `mview.xml`. A trigger does very little:

```sql
-- simplified
CREATE TRIGGER ... AFTER UPDATE ON catalog_product_entity_decimal
FOR EACH ROW
  IF (NOT (NEW.value <=> OLD.value)) THEN
    INSERT INTO catalog_product_price_cl (entity_id) VALUES (NEW.entity_id);
  END IF;
```

The changelog table (suffix `_cl`) holds an increasing `version_id` and an entity ID. Every minute, cron does this:

1. Read the last processed version.
2. Read the newest version in the changelog.
3. Collect the **distinct** IDs between them.
4. Reindex those IDs in batches, 1,000 by default.
5. Save the new version.

Why this works well:

- **It stores only IDs, not values.** The indexer always reads current data, so running it twice is safe.
- **Repeated changes merge.** If an import touches product 42 fifty times, it is indexed once.
- **Triggers see every write,** including direct SQL from an import script. Application events would miss those.
- **Each index has its own position.** A slow index does not hold back the others.
- **A failure does not move the position.** The next run tries again.

There is a cost. Triggers add work to every write, are hard to see when debugging, and several indexes watching one table mean several inserts per change.

## Method 2: full rebuild with a table swap

Some changes affect everything, and sometimes you need a clean start. For prices, Magento builds a second table while customers keep reading the first:

1. Empty `catalog_product_index_price_replica`.
2. Fill it in batches.
3. Swap the names in one `RENAME TABLE` statement.

```text
price          -> price_outdated
price_replica  -> price
price_outdated -> price_replica
```

MySQL performs the renames as one atomic operation. Readers see the old table or the new one, never a half-built one.

During a rebuild, the incremental view is **suspended**. New changes still go into the changelog, and are processed when the view resumes. Nothing is lost while the rebuild runs.

## Making the rebuild faster

**Split by dimension.** The price index can be split into separate tables by website, by customer group, or by both. Smaller tables are easier to fill and swap.

**Run in parallel.** With `MAGE_INDEXER_THREADS_COUNT` set, Magento forks PHP processes and gives each one a dimension.

**Fit batches in memory.** Magento estimates the row size and adjusts MySQL's temporary table limits. A batch that spills to disk is much slower.

**Retry conflicts.** A price batch that hits a deadlock is tried up to three times.

More threads are not always better. The work happens in MySQL, so too many threads slow down checkout. Watch database load, not only the reindex time.

## Doing this in PostgreSQL: a trap

We want the same design for ecomminux: one change log, written in the same transaction as the change. The obvious reader is wrong:

```sql
SELECT * FROM change_log WHERE seq > $last ORDER BY seq;
```

PostgreSQL gives out sequence numbers when a row is **inserted**, not when it is committed:

```text
Transaction A: inserts, gets seq 1, still running
Transaction B: inserts, gets seq 2, commits
Indexer:       sees only seq 2, saves its position as 2
Transaction A: commits
Indexer:       reads seq > 2 and never sees seq 1
```

We reproduced this on PostgreSQL 18, and change 1 was lost permanently. No error appears. One product simply shows the wrong price.

### A fix that is not enough

> **Correction, 25 December 2026:** the first version of this post recommended the fix below. It loses nothing, but it can return changes in the wrong order.

The common advice is to store the transaction ID, read only transactions older than every one that is still running, and sort by `(xid, seq)`. It has two problems:

- **Wrong order.** PostgreSQL gives a transaction its ID at its first write. Transaction B can get its ID first, wait for a lock, and change a product *after* transaction A. In our test with 20 writers on 50 records, 4,485 of 15,928 changes were in the wrong order for their record.
- **It stops for strangers.** A long write transaction in *any* database on the same server delays the reader.

### What works: read by snapshot

A PostgreSQL snapshot says which transactions were finished at one moment. Save it as the reader's position. The new changes are those that are finished in the new snapshot and were not finished in the old one:

```sql
CREATE TABLE change_log (
  seq       bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  xid       xid8   NOT NULL DEFAULT pg_current_xact_id(),
  entity    text   NOT NULL,
  entity_id bigint NOT NULL
);
CREATE INDEX ON change_log (xid);

-- First: SELECT pg_current_snapshot() gives $new. $old is the saved position.
SELECT seq, entity, entity_id
FROM change_log
WHERE xid >= pg_snapshot_xmin($old::pg_snapshot)
  AND xid <  pg_snapshot_xmax($new::pg_snapshot)
  AND NOT pg_visible_in_snapshot(xid, $old::pg_snapshot)
  AND pg_visible_in_snapshot(xid, $new::pg_snapshot)
ORDER BY seq;
```

When the work is done, save `$new` as the position. In the same test, with the reader killed 139 times, no change was missed and none was in the wrong order.

Three things to know:

- Write to the log at the **end** of the transaction, while it still holds the locks of the rows it changed. Then `seq` follows the real order for each row.
- To read in smaller parts, keep `$new` until the whole part is done, and also remember the last `seq`.
- Transaction IDs belong to one server. After we restored a backup on another server, the reader saw none of its 1.1 million changes, without an error. Compare `system_identifier` from `pg_control_system()` at the start, and rebuild if it is different.

## What ecomminux will do

| Magento | ecomminux |
|---|---|
| One changelog per index, written by triggers | One shared log, written by commands. Optional triggers for shops that also write with SQL |
| Cron each minute | A worker that asks for new changes after a short pause |
| Row per product, website and group | Row per product and market. Customer rules are applied at read time |
| Replica table and rename | New version, catch up from the log, then switch |
| Forked processes | Worker tasks with a fixed limit on database connections |

We should also measure **index delay**, the time from a commit until the change is visible. It tells a merchant more than "the last reindex took 40 minutes".

## Read the code

- [`Subscription.php`](https://github.com/magento/magento2/blob/8a698c4f04050078bc73ee03877dc550e8522191/lib/internal/Magento/Framework/Mview/View/Subscription.php): creates triggers
- [`View.php`](https://github.com/magento/magento2/blob/8a698c4f04050078bc73ee03877dc550e8522191/lib/internal/Magento/Framework/Mview/View.php): incremental update
- [`Full.php`](https://github.com/magento/magento2/blob/8a698c4f04050078bc73ee03877dc550e8522191/app/code/Magento/Catalog/Model/Indexer/Product/Price/Action/Full.php): full price rebuild
- [`ActiveTableSwitcher.php`](https://github.com/magento/magento2/blob/8a698c4f04050078bc73ee03877dc550e8522191/app/code/Magento/Catalog/Model/ResourceModel/Indexer/ActiveTableSwitcher.php): table swap
