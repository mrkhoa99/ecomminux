# Research: Send emails

## The library

**Decision**: `lettre` 0.11, without its pool of connections.

**Rationale**: it is the usual library for SMTP in Rust, and nobody should write TLS and headers themselves. Each channel can have another server, and a shop
sends few emails, so a new connection for each one is fine.

**Certificates**: they are inside the program (`webpki-roots`), because our container has none.

## Only SMTP

**Decision**: no interfaces of single companies.

**Rationale**: every company for emails also speaks SMTP. A project that needs more can replace the same service.

## When to try again

| The server | Then |
|---|---|
| does not answer, or says "later" (4xx) | again |
| refuses the user or the password (530, 534, 535, 538) | again. Staff can repair it meanwhile |
| refuses the email for good (other 5xx) | not again |
| A setting is missing | again. The error names it |

The job tries for about 1.5 hours. A code works for an hour after each attempt, because each one has a new code.

## No name in the email

**Decision**: the email does not say "Hello Anna".

**Rationale**: an address is not proven. Somebody could register the address of a stranger with an advertisement as the name, and the shop would send it.

## The trial

**Decision**: the request sends the email itself, before its transaction, and answers with the reason if it fails.

**Rationale**: staff want to know at once whether the password is right. With a job, they would have to look into a list.

**Only to the sender**: otherwise it would be a way to write to strangers.
