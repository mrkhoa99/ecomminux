# Research: Tagged cache

## 1. Where answers are

**Decision**: in the memory of each copy. It is the fastest place, and needs no other service.

- *A table in PostgreSQL*: shared, but it costs a trip to the database for each answer, and a write for each new one.
- *Redis*: must stay optional. It could come later behind the same functions.

## 2. How a copy hears of a clear

**Decision**: clears are rows in a table, written in the transaction of the change. Each copy asks for new ones every 250 ms, with one small
query on a connection of its own. If the last successful question is older than one second, the copy gives no kept answer.

- *`LISTEN` and `NOTIFY`*: faster, but a connection can be lost without a sign, and then a wrong answer stays. It would need the same
  questions as a protection. It also makes all commits with a message wait for each other.
- *A question for each answer*: always exact, but it needs the database for everything, also for what takes less time than the question.
- *The change log*: a list depends on the index, which follows later than the change. So the one who knows must say what to clear, and when.

## 3. The order of clears

Transactions are not saved in the order of their IDs. So a copy remembers the snapshot of its last question, as the readers of the change log
do, and asks for everything that was not visible in it. These numbers belong to one database server. So a copy forgets everything when its connection is new.

## 4. Data that changes while an answer is made

**Decision**: every look at the table has a number. An answer remembers the number of the last look before it was begun. If one of its tags was
cleared in a later look, it is not kept. A clear that arrives after that removes it as usual. For this, a copy remembers the clears
of the last minute. An answer that took longer is not kept.

## 5. When old clears are removed

**Decision**: every 10 minutes, one copy removes the clears that were already visible 10 minutes before, and counts these removals. A copy that
finds two or more new removals may have missed something, and forgets everything. So no clock is needed for this to be right.

- *By their age*: a transaction can stay open for longer than that, and its clears would be removed before anybody saw them.

## 6. Many requests at once

**Decision**: the first one makes the answer, and the others wait for it. While it is less than a second old, they all get it, also if it is not kept
because it was cleared meanwhile or is too large. Otherwise, and after a failure, they all make it at the same time, as without a cache. My first
version let them make it one after the other. With constant clears, 20 requests took 8 seconds instead of 0.4.

Whoever comes after that begins a new turn. Otherwise one failure would switch the cache off for as long as requests overlap.

## 7. Results

On a laptop, with PostgreSQL in a container.

| Criterion | Result |
|---|---|
| SC-001 | 3.1 million answers from three copies in 12 seconds, with constant edits and 24 cut connections. None was older than a second. 2,334 were made |
| SC-002 | with 100,000 answers and 8 callers, half within 0.4 µs, 99% within 2 µs |
| SC-003 | made once |
