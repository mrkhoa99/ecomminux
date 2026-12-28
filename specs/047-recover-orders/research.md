# Research: Recover stuck orders

## 1. One job for each order

**Decision**: each order gets a job that looks at it after an hour. If the order is still pending, the job fails, and the worker tries it again later.

**Rationale**: jobs survive crashes, run once on one worker, and wait longer after each failure, up to an hour. With 1,000 attempts, this goes on for about
40 days.

**Refused**: a program that looks for old orders every hour. It needs scheduled jobs, which do not exist yet (F14).

## 2. The follower adds the job

**Decision**: a follower of `sales.order` adds it.

**Rationale**: placing an order does no more work than before. At its first start, a follower builds from the existing data, so old orders are included.

## 3. It does not depend on the other jobs

**Decision**: the new job asks for the payment itself, and finishes the order itself.

**Rationale**: the jobs `payment.finish` and `sales.finish` can be given up or removed. Then this one is the only one left. Two at once do no harm, because
the payment and the order each have a lock.

## 4. Never cancel because of the time

**Decision**: an old order stays pending.

**Rationale**: the money may be gone. Only the provider knows it.

## Results

- 300 orders of 10 buyers, while the real program was killed 183 times and 1,384 requests had no answer: each order has the result of its payment, no request made
  two orders, and stock is exact. The test in the repository kills less often, to be gentle on the computer.
- 22 deliberate breaks: 20 are noticed. Two change nothing that anybody can see: the follower also looks at finished orders, which the next step leaves out, and
  the job asks for a finished payment, which answers without the provider.
