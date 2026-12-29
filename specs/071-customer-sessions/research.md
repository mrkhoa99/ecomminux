# Research: Sessions in the module `customer`

## A contract of its own

**Decision**: `Sessions` has two questions: whose session a text is, and whether a session is still open.

- **Refused: one contract for staff and customers.** Then the module for staff would know customers too, and a mistake there could make a customer out of a staff member. A project may also want only one of the two.
- **Refused: a [service](../../docs/guides/replace-a-service.md) that a project can replace.** A service has always a default. Here nothing must be able to answer when the module is missing.

## Who gets which secret

**Decision**: the framework looks at the start of the text, `ecomminux_customer_`, and asks only the module that it is for. `random_text` with this start makes a new one.

**Rationale**: no module sees the secrets of the other one.

## What the module cannot say

**Decision**: it gives the ID of the customer and of the session. The framework makes the `Caller`, and refuses every permission.

## One more trip to the database

One statement set the time limit and looked for the session until now. The framework now sets the limit, and the module then asks its table. See the results below.

- **Refused: keeping the answers in memory.** A new password must end all old sessions at once, on every copy.

## Moving the table

**Decision**: `ALTER TABLE ... SET SCHEMA`. It keeps the rows, IDs and indexes, and takes the same short time for any size.

There is no foreign key to the account, as before. A key would have to be checked for all rows during the update, and no account is ever deleted today. The spec that deletes accounts must delete the sessions too.

## Results

On a MacBook, with PostgreSQL in Docker, a million accounts and two million sessions: reading an empty cart takes 2.1 ms as a guest and
2.6 ms as a customer. So recognising a customer costs about 0.5 ms. The goal is less than 1 ms.

12 deliberate breaks: 10 were noticed at first. The other two, about a session that ends after the customer is known, have tests now.
