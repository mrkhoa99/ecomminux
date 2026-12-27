# Research: Price lists

## 1. Which price counts

**Decision**: the lowest.

- *A number for the importance of each list*: staff must then know all lists to understand a price, and a forgotten list can make a sale dearer than the normal price.
- *A list replaces the base price*: the same problem. It could make things dearer, but for that staff can change the base price.

It also makes the former price simple. The lowest price of a time is the lowest of all prices that counted at any moment in it. It does not matter which one won at which moment.

## 2. The past

**Decision**: each price has the moment since when it is as it is. Before a price or the period of its list changes, the time that it has really counted goes to `past_price`.
A price counted from the later one of its own moment and the start of its list, until the earlier one of now and the end of its list. Only prices for one piece go there.

- *A row for each price at each start and end*: somebody would have to write at midnight, and a worker that stands still would make prices wrong.
- *The change log*: it says that something has changed, but not the old price.
- *One table with all periods, also the present*: each new period would need a row for each price of the list, also if nobody ever asks.

A list that has ended keeps its prices and period. It needs no copy, until somebody changes it.

## 3. The clock

**Decision**: the clock of the database, read after the locks. Several servers can have different times, and a transaction that has waited for a lock must not
write an earlier moment than the one before it.

**A running sale that gets another end goes on.** Nothing is copied, and its beginning stays. Otherwise the 30 days before "the beginning" would contain the sale itself,
and the former price would disappear.

## 4. When did the reduction begin?

**Decision**: when the price that counts now began to count: the start of the list, or the moment when this price was set, if that was later. The 30 days before that moment count.

The law (Directive 98/6/EC, Article 6a) says "the lowest price applied by the trader during a period of time not shorter than 30 days prior to the application of the price reduction". Countries may
allow the first price for a sale that gets cheaper step by step. We take the strict way, which is right everywhere.

This is not legal advice, and the guide says so.

## 5. Changing a period

**Decision**: one command replaces the name, the start and the end together. A field that is missing means "none". A command that changes only given fields could not take an end away.

## 6. Locks

**Decision**: every change of a list or of its prices first locks the list. So two callers on the same list wait in turn. Base prices are locked as in P1.

## 7. Results

Measured on a MacBook with PostgreSQL in Docker.

| Goal | Result |
|---|---|
| SC-001 | 18,000 random prices, 1,744 of them with a former price, are as in the model |
| SC-002, 20 ms | 99% within 11.4 ms, the middle is 5.6 ms. 20 lists with 100,000 prices each, and 500,000 past prices |
| SC-003, 10 seconds | 0.2 seconds |
| SC-004 | 10 callers, 240 changed prices, no gap in the past, no deadlock |

The index of the prices also contains the price. Without that, the 20 prices of a variant are read from 20 places, and SC-002 was 17.9 ms.

The clock of a query is read after its snapshot (`clock_timestamp()`, not `now()`). Otherwise a price that was saved in between would seem to begin in the future, and a variant that has only
prices in lists would have none for a moment.
