# What really happens when Magento places an order

*Source: Magento Open Source, commit `8a698c4`, December 2026. This describes the built-in `CatalogInventory` module, not Multi-Source Inventory.*

It is easy to imagine an order as one database transaction: take the stock, charge the card, save the order. It cannot work that way, because the payment provider is not in your database. Magento's code shows the compromises that a real system makes.

## Nested transactions that are not nested

Magento models save themselves inside a transaction, and one save often triggers others. MySQL does not support true nested transactions, so the adapter keeps a counter:

| Call | Level before | What MySQL sees |
|---|---|---|
| `beginTransaction()` | 0 | `BEGIN` |
| `beginTransaction()` | 1 | nothing |
| `commit()` | 2 | nothing |
| `commit()` | 1 | `COMMIT` |

What if the inner part rolls back? Magento cannot undo only that part, so it marks the whole transaction as broken. A later outer `commit()` throws an error: the rollback is incomplete.

This is a good rule. **Code that fails inside a transaction must not be ignored by the code outside it.** Catching the exception and continuing does not work.

## Side effects wait for the commit

Suppose you save a product and immediately clear its cache, but the transaction is still open. Another request can read the *old* row and cache it again.

Magento's answer is commit callbacks. `AbstractDb::save()` registers `afterCommitCallback` on the object, and the callbacks run only when the outermost transaction commits. A rollback discards them.

There is one limit to understand. Callbacks are held in PHP memory. If the process dies just after `COMMIT`, they never run. A callback that throws is only logged. This is acceptable for some work, but not for "tell the warehouse".

## Placing an order, step by step

**1. Lock the cart.** `CartMutex` takes a named lock and does not wait. If a customer double-clicks "Place order", the second request fails immediately.

**2. Take the stock, in its own transaction.** `registerProductsSale()` does this:

```text
BEGIN
SELECT ... FROM cataloginventory_stock_item
  WHERE item_id IN (...) FOR UPDATE
check quantities
UPDATE cataloginventory_stock_item SET qty = CASE ...
COMMIT
```

`FOR UPDATE` makes two buyers of the same product take turns. The code first looks up the primary keys and then locks by primary key, so it locks rows and not a wider range.

This runs *before* the order is saved. A comment in the code gives the reason: to keep the order transaction small. Popular products would otherwise stay locked during a payment call.

**3. Authorise the payment.** `$order->place()` calls the payment method.

**4. Save the order.** This is a separate transaction.

**5. If something throws, compensate.** Magento dispatches a failure event, and an observer returns the stock.

## Where the gaps are

This is a **saga**: separate transactions, with an action to undo each one. The undo runs in the same PHP process, so ask what happens if that process dies:

| The process dies after | Result |
|---|---|
| Stock taken (step 2) | Stock is reduced but there is no order |
| Payment authorised (step 3) | The customer's money is held but there is no order |

These cases are rare, but at high volume rare things happen. Shops usually find them through reconciliation. The lesson is not that Magento is wrong. The lesson is that **compensation in memory does not survive a crash.**

## A safer order of steps

Save your intention before you call the outside world:

```text
Transaction A:  reserve stock
                create the order as pending_payment
                save the idempotency key
                write the change log
COMMIT

Call the payment provider, using the same idempotency key

Transaction B:  confirm the order, or cancel it and release the stock
COMMIT
```

If the process dies, a `pending_payment` order is still in the database. A worker finds it, asks the provider what happened, and finishes the job. The idempotency key makes it safe to send the payment request again, if the provider supports such keys.

Stock and order now commit together, so step 2's gap is gone. The payment gap still exists, but it is **recorded and recoverable**.

## Do we need `SELECT ... FOR UPDATE`?

For a simple check, one conditional statement is enough:

```sql
UPDATE stock_level
SET reserved = reserved + 1
WHERE variant_id = 42 AND location_id = 1
  AND on_hand - reserved >= 1
RETURNING variant_id;
```

The database locks the row and checks the condition again after waiting. If no row comes back, there is no stock. We ran 40 attempts over 8 connections against 5 units on PostgreSQL 18, and exactly 5 succeeded.

A lock is still held until the transaction ends, so transactions must stay short. Never call another service while one is open.

## Rules for ecomminux

1. No network call inside a transaction.
2. Save the intention first, then act, then record the result.
3. Every external call has an idempotency key.
4. Side effects come from a table written in the same transaction, not from memory.
5. Always lock rows in the same order.
6. On a deadlock, retry the **whole** transaction, not only the last query.

## Read the code

- [`Mysql.php`](https://github.com/magento/magento2/blob/8a698c4f04050078bc73ee03877dc550e8522191/lib/internal/Magento/Framework/DB/Adapter/Pdo/Mysql.php): transaction counter
- [`AbstractResource.php`](https://github.com/magento/magento2/blob/8a698c4f04050078bc73ee03877dc550e8522191/lib/internal/Magento/Framework/Model/ResourceModel/AbstractResource.php): commit callbacks
- [`StockManagement.php`](https://github.com/magento/magento2/blob/8a698c4f04050078bc73ee03877dc550e8522191/app/code/Magento/CatalogInventory/Model/StockManagement.php): stock deduction
- [`QuoteManagement.php`](https://github.com/magento/magento2/blob/8a698c4f04050078bc73ee03877dc550e8522191/app/code/Magento/Quote/Model/QuoteManagement.php): order placement
