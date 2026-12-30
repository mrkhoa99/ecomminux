# Research: Attacks on sign-ins are seen

## No network address in the log

**Decision**: the warning has the ID of the request. The proxy gets the same ID in the header `request-id` of the answer, and can write it next to the address.

**Rationale**: FR-008 of [spec 063](../063-request-limits/spec.md) forbids network addresses in the log, because they are personal data. The row on the map had asked for the sender. The rule is older and has a reason, so it stays.

**Refused**: only a part of the address, or a number made from it. Both can be turned back, because there are few addresses.

## Counting in memory

**Decision**: the framework remembers up to 20 numbers for each sender, for 15 minutes. The numbers are made from the names of accounts, and differ in each copy of the program.

**Rationale**: a wrong password costs no other write in the database, and nothing private is saved.

**20 accounts**: a sender can try 60 passwords in a minute, so an attack is seen after some seconds. An office hardly has 20 people who mistype in 15 minutes.

## Part of the framework

**Decision**: `Database::wrong_password`. The modules `access` and `customer` both call it, so somebody who tries both is counted once.

## Checks

5 deliberate mistakes were all noticed: a warning for each try, a warning one try too early, a warning before a code is checked, blocked customers left out, and one account counted several times.
