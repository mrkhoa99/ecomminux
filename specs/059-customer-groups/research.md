# Research: Customer groups

## One group for each customer

**Decision**: a column of the account, and not a table between accounts and groups.

**Rationale**: with several groups, two prices could fit, and somebody would have to say which one counts.

## Groups from the beginning

**Decision**: `general`, `wholesale`, `retailer` and `vip`, as the maintainer asked. New customers are in `general`, so there is no "without a group".

**Rationale**: a price or a search never needs a special case for somebody without a group. `general` always has the ID 1 and cannot be deleted, because the
column of a new account points to it. The others are like the groups that staff add.

**Not in the change log**: the migration adds them before the shop starts. A reader of the log that needs all groups reads the list first.

## Deleting

**Decision**: refused while there are customers in the group.

**Rationale**: otherwise many customers would silently get other prices. The command locks the group, and whoever puts customers in it holds a weaker lock of it. So
one of them waits, and then sees what the other has done.
