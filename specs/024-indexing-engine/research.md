# Research: Indexing engine

## 1. How can readers use the old index during a rebuild?

**Decision**: two places, 0 and 1. The module has the number as a column, best as a table with two partitions. The kernel
knows which place is complete.

- *One new table for each rebuild*: the program would create and remove tables while the shop runs. Statements would need
  changing names, and the module could not use checked migrations.
- *Rename tables at the end*: this needs a lock against all readers, and waits for the slowest one.

## 2. How do changes get into the new place?

**Decision**: one worker does everything in turns: up to 500 changes into both places, then 500 records of the rebuild, and
again. A record that changes during the rebuild is written by both, always with its current data, and never at the same time.

- *Build in parallel with the changes*: a slow step of the rebuild could overwrite a newer record with older data. This is
  the mistake that is found last.
- *Build first, then catch up*: the old place would not get changes meanwhile, or two workers would be needed.

## 3. What if a worker is slow and another one takes over?

The lock on the reader of the change log ends with its connection. The worker may not know yet, and may still write.

**Decision**: a number in `kernel.index_state` that goes up with each take-over. Every write first changes the row with its
own number. So a new worker waits for a write that has begun, and an old one finds another number and stops.

## 4. When does a rebuild start?

At a higher version, at missed changes, and when an operator asks. A lower version does nothing: during an update, old and
new programs run together, and each would otherwise undo the work of the other.

## 5. Why does the old place stay for a minute?

A reader asks for the place first, and then reads. If the next rebuild emptied this place in between, the reader would
find nothing. No read of the shop may take longer than 30 seconds.

## 6. Results

Measured on a laptop with PostgreSQL 18 in a container, release build:

| What | Result |
|---|---|
| A step with 500 records, where the write alone takes 3.0 ms | 4.8 ms, so the engine adds 1.8 ms |
| Find the place to read | 0.3 ms |
| 100,000 small records | 1.0 s |

**A rebuild that never ended**: the first version waited for a step without records. While staff added records all the
time, each step found one or two new ones. Now a step with less than a full list is the last one, because later
records come through the change log anyway.
