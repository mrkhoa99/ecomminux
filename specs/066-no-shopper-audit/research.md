# Research: No audit entries of shoppers

## How much it is

Measured with typical rows and all indexes: an entry with one changed record needs 547 bytes. With 100,000 changes a day, this is about 20 GB a year. The change log needs 113 bytes
for 7 days, and a retry key 370 bytes for a day, so both stay below 100 MB.

## Which callers

**Decision**: no entries of visitors and customers. All others as before.

**Rationale**: the record answers "who of us did this?". What a shopper did is in the order.

**Refused**: 30 days for shoppers. It is still a second write for every step in a cart, and nobody had a question that it answers.

**Refused**: a flag of each command. A module could then hide what staff do, which FR-007 of spec 007 forbids.

## Other platforms

The maintainer asked how others do it. Adobe Commerce has a log of what people do in the admin, and not of shoppers. Medusa records admin, permission and sign-in requests.

For this comparison, parts of Medusa's `audit` package were read: its README, its options, its buffer and its migrations. It has a commercial licence, and spec 007 says that contributors do
not look at it. Nothing of it is used here: this spec only leaves out rows of our own table.
