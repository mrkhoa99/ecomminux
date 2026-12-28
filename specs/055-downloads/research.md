# Research: Downloadable products

## 1. What counts as a download

**Decision**: starting counts, with a command of its own. Afterwards, the buyer can read the file for 24 hours. **Rationale**: the platform asks the module before each part of a file.
Browsers read large files in many parts, and try again after a broken connection. **Refused**: count each request, because one download could use up the limit. Count when the last
byte was sent, because a buyer could always stop before it.

## 2. The limits of old orders

**Decision**: limits are only added, each with its time. An order uses the last ones from before it was placed. **Rationale**: a buyer keeps what was promised, without a row for each
order, and without a follower that could be late. **Refused**: copy the limits into each order when it is confirmed.

Files are different: every order has those of now. So a corrected book reaches all buyers, and a file that must go is gone at once.

## 3. The money

**Decision**: as for the first parcel, held money is taken before the download starts. The order, the money and the limits are checked before and after it. **Refused**: take it when
the order is confirmed. A shop that also ships would take money before anything has left.

Paying at the door is refused by `sales` if something is not shipped. But staff can change a shipped product into a download later, so the module checks it too.

## 4. Who can read a file

**Decision**: the buyer with an open download whose order is still confirmed, and staff who may change the files. **Refused**: an address with a signature. It could be passed on, and
would still work after the order was cancelled.

## 5. Many at once

The order is locked before anything is counted. The same lock is used for cancelling. For paid orders, the lock of the payment would be enough, but free orders have none.

## Results

On a MacBook, with PostgreSQL in Docker, a million old downloads and an order with 20 products:

| What | Middle | 99% | Goal |
|---|---|---|---|
| Start a download | 5.6 ms | 10.2 ms | 50 ms |
| Read a small file | 1.1 ms | 1.9 ms | - |

2,400 random actions of 6 people: about 650 answers with a download, none above its limit, without money or after a cancelled order.

37 deliberate breaks, some of them only after better tests: 36 are noticed. One changes nothing that anybody can see: without the first look at the state of an order, a pending one is refused by the second.
