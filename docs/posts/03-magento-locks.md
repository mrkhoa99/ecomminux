# Locks in Magento, and one that lets two people in

*Source: Magento Open Source, commit `8a698c4`, December 2026.*

A customer double-clicks "Place order". Cron starts a job while the last one is still running. Two administrators refund the same order. Each case needs one process to wait, or to stop.

Magento has two tools for this. **Row locks** protect data inside a transaction. **Named locks** protect a whole process. Choosing the wrong one causes bugs that appear only under load.

## Row locks

A row lock is `SELECT ... FOR UPDATE`. Other transactions that want to change the row wait until yours ends.

| Class | Locks | Protects |
|---|---|---|
| `Stock::lockProductsStock` | Stock item rows | Two buyers taking the last unit |
| `OrderMutex` | One `sales_order` row | Invoice, refund, shipment and cancel on the same order |
| `QuoteMutex` | Rows in `quote_id_mask` | Changes to the items in a cart |

`OrderMutex` shows a useful habit: it locks the row **before** the code loads the order. If you load first and lock second, you may be working with old data.

### Deadlocks

Transaction A locks order 1 and wants order 2. Transaction B locks order 2 and wants order 1. Neither can continue, so MySQL cancels one of them.

`DeadlockRecoveryExecutor` handles this for orders. It rolls back, waits a short random time, and runs the **whole transaction** again. Repeating only the failed query would be wrong, because the rollback also removed the earlier changes.

There is one important exception. Before an online payment action, Magento **turns the retry off**. The database can undo a row, but not a refund already sent to a payment provider. This is good evidence for a simple rule: do not call a payment provider inside a transaction.

## Named locks

Some work is not one row, or lasts longer than a transaction. For that, Magento has `LockManagerInterface`:

```php
lock(string $name, int $timeout = -1): bool
unlock(string $name): bool
isLocked(string $name): bool
```

A timeout of `0` means "do not wait". The default, `-1`, means "wait without a limit", so always choose a value in a web request.

What happens when the lock is busy matters as much as the lock:

| Used for | If busy | Why |
|---|---|---|
| Placing an order | Fail at once | The second click is a mistake |
| Cron group | Wait up to 60 seconds, then skip | The next run will do the work |
| Single-thread queue consumer | Do not start | One is enough |
| Rebuilding cached config | Wait briefly and read again | The other process is making the answer |

Indexers can also use a lock to **detect a crash**. With `indexer/use_application_lock` enabled, an indexer marked "working" whose lock is free is treated as invalid, so it is rebuilt. A status column cannot do this alone: a dead process cannot update its own status.

## Where a named lock lives

The `lock/provider` setting in `env.php` selects one of four:

| Provider | Uses | After a crash |
|---|---|---|
| `db` (default) | MySQL `GET_LOCK()` | Free when the connection closes |
| `file` | Operating system file lock | Free when the process ends |
| `zookeeper` | Temporary node | Free when the session expires |
| `cache` | A cache entry | Can remain for up to 2 hours |

The first three share a valuable property: something outside the process notices that it died.

Be careful with `file` when you have several web servers. Unless they share storage that supports file locks, each server has its own lock.

## The cache lock lets two people in

This is the logic of the `cache` provider, simplified:

```text
if the key exists:  busy
save the key with my signature
read the key back
if it has my signature:  I have the lock
```

Reading the key back looks safe, but the steps are separate:

```text
A: key exists?  no
B: key exists?  no
A: save "A"
A: read back "A"  -> A has the lock
B: save "B"
B: read back "B"  -> B has the lock too
```

We tested Magento's own class to see whether this really happens. Six PHP processes competed for one lock on a local Redis 7, holding it for about one millisecond each time. A separate atomic counter recorded when two were inside together. For comparison, we ran the same test with Redis's atomic `SET ... NX`. The totals are from three runs of six seconds:

| Lock | Acquired | Someone else already inside |
|---|---|---|
| Magento `cache` provider | 8,335 | **679 (8.1%)** |
| Atomic `SET ... NX` | 10,495 | **0** |

Please read this fairly. It is a stress test with constant competition, not a normal shop, so your rate would be much lower. We used a minimal Redis connection in place of Magento's cache layer, which changes the timing but not the logic. And **`cache` is not the default provider.** The result shows that the race is real, not how often you would see it.

If you use this provider, consider changing to `db`, especially on a busy checkout.

The atomic version makes the check and the save one operation:

```text
SET cart_lock_42 <random token> NX EX 30
```

Release it with a small script that deletes the key only if it still holds your token.

Even this has a limit. If your process pauses for longer than 30 seconds, the lock expires and another process enters. **A lock with an expiry time reduces conflicts, but cannot guarantee that there are none.**

## `COMMIT` does not release `GET_LOCK()`

A MySQL named lock belongs to the *connection*, not the transaction. We checked on MySQL 8.0:

| Moment | Can another connection take the lock? |
|---|---|
| The owner has committed but is still connected | No |
| The owner has disconnected | Yes |
| The owner's connection was killed | Yes |

This is helpful after a crash, but can surprise you in two cases:

- A connection pool or proxy may keep the connection open, and so the lock, after your code has finished. It may also send your next query through a different connection.
- In a multi-primary cluster such as Galera, do not assume that a lock on one node is visible on another.

PostgreSQL offers a choice. We checked these on version 18:

| Function | Released |
|---|---|
| `pg_advisory_lock` | When you unlock, or when the connection closes |
| `pg_advisory_xact_lock` | At `COMMIT` or `ROLLBACK`, automatically |

Use the second whenever the work fits in one transaction. You cannot forget to release it.

## A lock is not a guarantee

Locks can expire, be skipped by a new piece of code, or be configured badly. The final protection should be a rule in the database:

- A unique key on the cart or idempotency key makes a second order **impossible**.
- `CHECK (reserved <= on_hand)` makes overselling **impossible**.

Use the lock to avoid wasted work and to show a clear message. Use the constraint to be correct.

## What ecomminux will do

| Need | Tool |
|---|---|
| Reserve stock | One conditional `UPDATE`, plus a `CHECK` constraint |
| Change an order | Row lock first, then load |
| Run a job once | Advisory lock, with an owner check when saving the result |
| Stop duplicate orders | Unique idempotency key |
| Share queue work | `FOR UPDATE SKIP LOCKED` |
| Rebuild one cache entry | A lock inside each process. A few duplicate rebuilds are harmless |

None of these needs Redis.

Three questions before you add any lock:

1. What happens to the lock if this process dies now?
2. What should the second process do: wait, fail or skip?
3. If the lock fails, what still protects the data?

## Read the code

- [`Cache.php`](https://github.com/magento/magento2/blob/8a698c4f04050078bc73ee03877dc550e8522191/lib/internal/Magento/Framework/Lock/Backend/Cache.php): the cache provider
- [`Database.php`](https://github.com/magento/magento2/blob/8a698c4f04050078bc73ee03877dc550e8522191/lib/internal/Magento/Framework/Lock/Backend/Database.php): the default provider
- [`OrderMutex.php`](https://github.com/magento/magento2/blob/8a698c4f04050078bc73ee03877dc550e8522191/app/code/Magento/Sales/Model/OrderMutex.php) and [`DeadlockRecoveryExecutor.php`](https://github.com/magento/magento2/blob/8a698c4f04050078bc73ee03877dc550e8522191/lib/internal/Magento/Framework/DB/DeadlockRecoveryExecutor.php): row locks and retries
- [`CartMutex.php`](https://github.com/magento/magento2/blob/8a698c4f04050078bc73ee03877dc550e8522191/app/code/Magento/Quote/Model/CartMutex.php): placing an order
