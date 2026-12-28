# Research: Finish an order

## 1. Two ways, one command

**Decision**: the page of the buyer asks for the payment, and the shop also follows the results by itself. Both end in the same command. It locks the
order, and does nothing if the order is not pending any more.

**Rationale**: the buyer wants an answer in a second. But a page can be closed at any moment, so it cannot be the only way.

## 2. A follower that only adds jobs

**Decision**: a follower of `payment.payment` adds one job for each order whose payment has a result. The job finishes the order.

**Rationale**: a follower tries the same changes again until they succeed. If it finished the orders itself, one broken order would stop all others for
ever. A job fails alone. The follower and the job are saved with the place in the change log, so no result is missed.

**Refused**: a call from `payment` to `sales`, because modules announce changes through the log.

## 3. The result comes from outside of the transaction

**Decision**: the command gets the result, and does not read the payment.

**Rationale**: a final result never changes again (Y1), so it cannot be old. A result that is not final changes nothing.

## 4. The answer for the buyer

**Decision**: `POST .../payment` is an endpoint that prepares something: it asks the provider, up to 20 seconds, and then finishes the order.

**Rationale**: the platform has this already since O1. Asking the provider is safe to repeat, so the rule for `prepare` becomes "it must be safe to
repeat" instead of "it must not change anything".

The answer is saved with the retry key. To ask again, a client uses a new key.

## 5. Declined means cancelled

**Decision**: a declined payment cancels the order at once.

**Rationale**: the goods are free for others in the same moment. **Refused**: a second try for the same order. It would hold goods for buyers who have
left, and needs its own rules for how long.

## 6. The word for the reason

**Decision**: the order says `payment_declined`. Why the bank has declined is in the payment.

**Rationale**: O5 adds other reasons. The answer for the buyer has both.

## Results

On a MacBook, with PostgreSQL in Docker with 2 processors:

| What | Middle | 99% | Goal |
|---|---|---|---|
| Finish an order with 20 lines | 5.1 ms | 13.6 ms | 50 ms |
| Place an order with 20 lines | 15.9 ms | 34.3 ms | 150 ms |

1,000 random orders of 10 buyers, while a worker did the same work and 502 requests were stopped halfway: each order has the result of its payment, and
all counters are exact.

28 deliberate breaks: 22 were noticed at first. The test with 20 callers did not test the lock of the order, because the lock of the payment let only one caller
through. Now the result is known before the callers meet. After better tests, 26 are noticed. Two change nothing that anybody can see: giving back again what was
given back already, and looking at finished orders when the follower starts.
