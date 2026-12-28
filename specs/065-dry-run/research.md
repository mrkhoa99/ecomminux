# Research: Dry run

## How

**Decision**: do the change in a transaction, and take it back.

**Rationale**: the answer is exact, because the same code has run on the same data. No module has to write anything for it.

**Refused**: a second function in each command that says what it would do. It would be wrong as soon as somebody forgets to change both.

## A header

**Decision**: `Dry-Run: true` at the same address, with the same body.

**Rationale**: a client sends the same request twice, once with the header. An agent cannot send something else by mistake.

**The danger** of a header is that somebody who does not know it ignores it. So each endpoint either does a dry run or refuses, other values than `true` and `false` are refused, and
the answer has the same header.

## Which endpoints

**Decision**: only those whose command needs nothing before its transaction.

**Rationale**: what is prepared can call a company, for example ask for the state of a payment. A transaction that is taken back does not take this back.

## The audit record

**Decision**: a dry run is only in the log of the program.

**Rationale**: the record says who changed what. An entry for a change that never was would make staff look for it. A refused permission is still recorded, because it shows
that somebody tries what they may not do.
