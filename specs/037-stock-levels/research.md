# Research: Stock levels

## 1. Two ways to change a level

**Decision**: a count sets the number and needs the version that was read. A correction adds or takes away, and needs no version.

**Rationale**: "there are 12" is only true for the moment of counting. If something was sold in between, 12 is wrong. "Two are broken" is always true, so two corrections can follow each other.

## 2. The first level

**Decision**: a command first adds the missing rows with version 0, then locks all rows in the order of the variants and locations.

**Rationale**: there is then always a row to lock. Two first counts at the same time cannot both be right, and the second one sees the first. If the command fails, the rows were never there.

## 3. The history

**Decision**: each change is a row with the change and the level after it. The function that saves a level also writes it.

**Rationale**: the sum of the changes must be the level. This finds mistakes in the code too, and the tests use it.

**Refused**: calculating the level from the history. Every cart would add up thousands of rows.

## 4. A file wins

**Decision**: a file has no versions. Its numbers replace the levels, with the reason `loaded`.

**Rationale**: another program is the owner of the numbers then. Orders that it does not know yet are a question for I2.

## 5. Results

Measured on a MacBook, with a PostgreSQL that may use two processor cores:

| What | Goal | Result |
|---|---|---|
| A new file with 100,000 variants at 2 locations | 5 minutes | 98 s |
| The same file again | 1 minute | 1.5 s |
| 100 variants at 10 locations, with 1,000,000 levels, 99 of 100 cases | 10 ms | 4.8 ms (middle: 3.0 ms) |
