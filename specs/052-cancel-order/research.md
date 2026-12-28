# Research: Cancel an order

## 1. The payment remembers it

**Decision**: `cancelled_at` in the payment. Each new result of a cancelled payment starts the way back. **Rationale**: a card payment can be approved after the order is
cancelled. **Refused**: a follower in `sales` that refunds late payments. The money would depend on a second module, and on a second place that knows the rules.

## 2. A payment without a result

**Decision**: the order is cancelled at once. A payment that nobody has asked for is declined at once. For one that was asked, the shop goes on asking what became of it, but
never sends it again. **Refused**: wait for the result before cancelling. The goods would stay reserved because a provider is slow.

If the provider has never heard of it, the last request may still be on its way. So this only counts as declined one hour after the order was cancelled.

## 3. Held money

**Decision**: a third kind of move, `release`, with the same key, job and states as the others. **Rationale**: the same questions after a crash.

If a capture is on its way, nothing else starts. Its result decides: taken money is refunded, and refused means that the money is still held, so it is released.

## 4. What is still owed

**Decision**: `owes` in the payment is true until all money is back. It is calculated again after each step. An index has only those that owe. **Refused**: calculate it for the
list. It would read all cancelled orders of all years.

## 5. No second try by itself

**Decision**: a refused refund or release is not tried again. Staff see it. **Rationale**: a provider that refuses once usually refuses again.

## 6. Money that staff have received

**Decision**: nothing is entered by itself. **Rationale**: only the person who sends it knows that it was sent.

## 7. A provider that cannot refund

**Decision**: the order is cancelled, and the payment stays in the list. **Refused**: refuse to cancel. The goods would stay reserved.

After staff have refunded on the website of the provider, they enter the refund like one by hand. This is new, and only for cancelled payments.

## 8. Buyers

**Decision**: only pending orders. **Rationale**: the shop may have sent the parcel, and does not know it before O6. A buyer would get both the goods and the money.

## 9. Reasons

**Decision**: a short list, because buyers see it: `cancelled_by_buyer`, `not_available`, `not_accepted`, `other`. **Refused**: a free text. Staff would write things into it that a
buyer must not read.

## Results

On a MacBook, with PostgreSQL in Docker:

| What | Middle | 99% | Goal |
|---|---|---|---|
| Cancel an order with 20 lines | 11.3 ms | 14.9 ms | 50 ms |

1,000 random orders with lost requests, lost answers and refused captures: 501 were cancelled, and 91 captures were asked for. The bank has no money of a cancelled order, and all
counters are exact.

22 deliberate breaks: 21 were noticed at first. The usual job of a payment did the work of the job for cancelled payments. After a better test, all 22 are noticed.
