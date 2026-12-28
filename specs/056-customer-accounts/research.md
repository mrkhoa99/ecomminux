# Research: Customer accounts

## A customer is a caller

**Decision**: `Caller` gets the kind `customer 12`. Its session is checked before every command, as an access key is.

**Rationale**: spec A1 has planned it. Carts and orders belong to the text of a caller, so they follow the customer to every device. The audit record says who it was.

## One header

**Decision**: the text of a session begins with `ecomminux_customer_` and is sent as `Authorization: Bearer`.

**Rationale**: a client that is not known any more gets the same answer 401 as with an access key, and never continues as a guest by mistake. Cookies belong to the storefront,
which keeps the text on its server or in a cookie that scripts cannot read.

## Hashes outside the transaction

**Decision**: Argon2id with 19 MB of memory and 2 rounds, which OWASP recommends. It is calculated in the prepare step, on a thread for slow work, at most 4 at once.

**Rationale**: a hash takes tens of milliseconds. In a transaction, a few sign-ins would hold all connections to the database. Without a limit, strangers could fill the memory.

**What follows**: the password can change between the check and the command. So the command locks the account, and compares the saved hash with the one that was checked.

## An address without an account

**Decision**: the password is compared with a hash that fits nothing.

**Rationale**: without this, the answer is faster, and says that there is no account.

## Counting wrong passwords

**Decision**: two columns in the account. A command of its own counts, because a command that fails saves nothing. The command that signs in checks the block again under the lock.

**Refused**: counting by the address of the sender. The platform does not know it behind a proxy, and F20 will decide this.

**The price**: somebody can block the account of another person for 15 minutes. A reset opens it.

## The code of a reset

**Decision**: the request saves only that somebody has asked. The job makes the code, saves its fingerprint, and then gives it to the messenger.

**Rationale**: a job that fails is kept, so it must not have a secret. If the job runs again, the message has a new code and the one before does not work.

## Results

On a MacBook, with PostgreSQL in Docker, a million accounts and two million sessions:

- Reading an empty cart takes 2.1 ms as a guest and 2.4 ms as a customer. So recognising a customer costs about 0.3 ms. The goal is less than 1 ms.
- A sign-in takes 17 ms, most of it for the hash.
- Of 100 wrong passwords at once, 10 are counted and 90 are blocked.

24 deliberate breaks: 20 were noticed at first, and one more after a new test, for two requests that have both found the same code. The other three change no answer: two only
save the time of a hash, and one is a second check of the same thing.
